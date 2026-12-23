//! What of a page is in view.
//!
//! Vello encodes everything it is given, so with the view on a part of a
//! large page most of the work was for layers that nobody sees. Here they are
//! left out before their contents are copied. A layer is left out only when
//! nothing it could paint is in view: in doubt it is drawn.
use designer_core::{
    EffectKind, LineHeight, Node, NodeKind, Page, PathData, PathSegment, Rect, TextSizing,
    TextStyle, effects::grown,
};

use crate::{
    document::{DrawItem, Shape, ViewTransform, collect},
    effects::{clipped, common, painted, union},
};

/// Pixels around the target that count as seen, for soft edges.
const MARGIN: f64 = 2.0;
/// Width of a letter, at most, in font sizes.
const WIDEST_LETTER: f64 = 2.0;

/// The items of [`crate::document::display_list`] that a target of a size in
/// pixels shows, in the same order.
pub fn visible_items(page: &Page, view: ViewTransform, size: (u32, u32)) -> Vec<DrawItem> {
    let (left, top) = view.to_page(-MARGIN, -MARGIN);
    let (right, bottom) = view.to_page(f64::from(size.0) + MARGIN, f64::from(size.1) + MARGIN);
    let seen = Rect::new(left, top, right - left, bottom - top);
    let base = Some(page.background);
    let mut items = Vec::new();
    // What a layer blurs behind it may start out of view, and the picture of
    // it is kept while the view moves, so it needs every layer.
    let early = (!page.nodes.iter().any(blurs_behind)).then_some(seen);
    for node in &page.nodes {
        let start = items.len();
        let clips = &mut Vec::new();
        collect(node, (0.0, 0.0), 1.0, base, early, clips, &mut items);
        // The rest was looked at when it was made.
        if early.is_some() {
            keep(&mut items, start, |item| {
                let effect = matches!(item.shape, Shape::BoxShadow { .. } | Shape::Effect { .. });
                !effect || shows(item, seen)
            });
        }
    }
    if early.is_none() {
        keep(&mut items, 0, |item| shows(item, seen));
    }
    items
}

/// Leave out some of the items from `start` on.
fn keep(items: &mut Vec<DrawItem>, start: usize, wanted: impl Fn(&DrawItem) -> bool) {
    let mut kept = start;
    for index in start..items.len() {
        if wanted(&items[index]) {
            if index != kept {
                items.swap(index, kept);
            }
            kept += 1;
        }
    }
    items.truncate(kept);
}

fn blurs_behind(node: &Node) -> bool {
    let blurs = |effect: &designer_core::Effect| effect.kind == EffectKind::BackgroundBlur;
    node.effects.iter().any(blurs) || node.children.iter().any(blurs_behind)
}

/// Whether what a node paints itself, without what it holds or its effects,
/// may be in view.
pub(crate) fn may_show(node: &Node, bounds: Rect, seen: Rect) -> bool {
    // Any alignment of the outline is within its whole width.
    let outline = node
        .stroke
        .map_or(0.0, |stroke| stroke.width.max(0.0) * 1.5);
    if common(grown(bounds, outline), seen).is_some() {
        return true;
    }
    match &node.kind {
        NodeKind::Text { content, style } => {
            common(text_reach(content, style, bounds), seen).is_some()
        }
        NodeKind::Path { path } => common(grown(path_reach(path, bounds), outline), seen).is_some(),
        _ => false,
    }
}

/// Whether an item may be in view.
fn shows(item: &DrawItem, seen: Rect) -> bool {
    let Some(seen) = clipped(seen, &item.clips) else {
        return false;
    };
    if painted(item).is_some_and(|area| common(area, seen).is_some()) {
        return true;
    }
    match &item.shape {
        Shape::Text { content, style } => {
            common(text_reach(content, style, item.bounds), seen).is_some()
        }
        Shape::Path(path) => {
            let outline = item.stroke_width.unwrap_or(0.0);
            common(grown(path_reach(path, item.bounds), outline), seen).is_some()
        }
        _ => false,
    }
}

/// An area that holds a text wherever its letters go: they may leave the box
/// when it is too small, or when their font is not in this computer.
fn text_reach(content: &str, style: &TextStyle, bounds: Rect) -> Rect {
    let letter = style.size * WIDEST_LETTER + style.letter_spacing.max(0.0);
    let longest = |parts: &mut dyn Iterator<Item = &str>| {
        parts.map(|part| part.chars().count()).max().unwrap_or(0) as f64 * letter
    };
    let breaks = content.lines().count().max(1) as f64;
    let (width, lines) = if style.sizing == TextSizing::AutoWidth {
        (longest(&mut content.lines()), breaks)
    } else {
        // Every line but the last is at least half full, or ends with a word
        // that needed the next one.
        let letters = content.chars().count() as f64;
        let full = 2.0 * letters * letter / bounds.width.max(1.0);
        (
            longest(&mut content.split_whitespace()),
            breaks + full.ceil().min(letters),
        )
    };
    let line = match style.line_height {
        LineHeight::Auto => 0.0,
        LineHeight::Percent(percent) => style.size * percent / 100.0,
        LineHeight::Pixels(pixels) => pixels,
    }
    .max(style.size * 2.0);
    let (more, down) = (
        (width - bounds.width).max(0.0),
        (lines * line - bounds.height).max(0.0),
    );
    // It may go to both sides, as it can be aligned to any of them.
    let area = Rect::new(
        bounds.x - more,
        bounds.y,
        bounds.width + 2.0 * more,
        bounds.height + down,
    );
    grown(area, style.size)
}

/// The box of a path with its control points, which may be out of its bounds.
fn path_reach(path: &PathData, bounds: Rect) -> Rect {
    let mut area = bounds;
    let mut add = |point: designer_core::PathPoint| {
        let (x, y) = (
            bounds.x + point.x * bounds.width,
            bounds.y + point.y * bounds.height,
        );
        area = union(area, Rect::new(x, y, 0.0, 0.0));
    };
    for (start, segments, _) in path.contours() {
        add(start);
        for segment in segments {
            match *segment {
                PathSegment::LineTo { end } => add(end),
                PathSegment::CubicTo {
                    control1,
                    control2,
                    end,
                } => [control1, control2, end].into_iter().for_each(&mut add),
            }
        }
    }
    area
}
