//! Vector geometry of Figma files: SVG path data placed in a layer's bounds.

use designer_core::{PathContour, PathData, PathPoint, PathSegment, Rect};

/// Linear part of a transform, as in `x' = a x + c y`, `y' = b x + d y`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Turn {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
}

impl Turn {
    pub const NONE: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
    };

    /// Clockwise on screen, in radians.
    pub fn rotation(angle: f64) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
        }
    }

    /// This turn applied after `inner`.
    pub fn after(self, inner: Self) -> Self {
        let (ax, ay) = self.apply((inner.a, inner.b));
        let (cx, cy) = self.apply((inner.c, inner.d));
        Self {
            a: ax,
            b: ay,
            c: cx,
            d: cy,
        }
    }

    pub fn apply(self, (x, y): (f64, f64)) -> (f64, f64) {
        (self.a * x + self.c * y, self.b * x + self.d * y)
    }

    pub fn is_none(self) -> bool {
        [self.a - 1.0, self.b, self.c, self.d - 1.0]
            .iter()
            .all(|difference| difference.abs() < 1e-6)
    }
}

type Point = (f64, f64);

#[derive(Clone, Copy)]
enum Segment {
    Line(Point),
    Cubic(Point, Point, Point),
}

struct Contour {
    start: Point,
    segments: Vec<Segment>,
    closed: bool,
}

/// A path in a layer, and where the layer has to be to hold it.
pub(crate) struct Placed {
    pub path: PathData,
    /// Relative to the corner of the bounds that were given.
    pub bounds: Rect,
}

/// Read the outlines `data` and fit them to a layer that measures
/// `width` × `height` once turned. `size` is what it measures before.
pub(crate) fn place(
    data: &[&str],
    even_odd: bool,
    turn: Turn,
    size: Option<(f64, f64)>,
    (width, height): (f64, f64),
) -> Option<Placed> {
    let mut contours = Vec::new();
    for data in data {
        contours.extend(parse(data)?);
    }
    if contours.is_empty() {
        return None;
    }
    if !turn.is_none() {
        for contour in &mut contours {
            contour.start = turn.apply(contour.start);
            for segment in &mut contour.segments {
                *segment = match *segment {
                    Segment::Line(end) => Segment::Line(turn.apply(end)),
                    Segment::Cubic(a, b, end) => {
                        Segment::Cubic(turn.apply(a), turn.apply(b), turn.apply(end))
                    }
                };
            }
        }
        // Back to the corner of the box that holds it.
        let (left, top) = match size {
            Some((w, h)) => {
                let corners = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)].map(|p| turn.apply(p));
                corners
                    .iter()
                    .fold((f64::MAX, f64::MAX), |(x, y), p| (x.min(p.0), y.min(p.1)))
            }
            None => {
                let area = extent(&contours);
                (area.x, area.y)
            }
        };
        for contour in &mut contours {
            let back = |p: &mut Point| *p = (p.0 - left, p.1 - top);
            back(&mut contour.start);
            for segment in &mut contour.segments {
                match segment {
                    Segment::Line(end) => back(end),
                    Segment::Cubic(a, b, end) => {
                        back(a);
                        back(b);
                        back(end);
                    }
                }
            }
        }
    }
    // The outline of a stroke sticks out of the layer it belongs to.
    let area = extent(&contours);
    let sticks_out = area.x < -0.01
        || area.y < -0.01
        || area.x + area.width > width + 0.01
        || area.y + area.height > height + 0.01;
    let bounds = if sticks_out {
        let (x, y) = (area.x.min(0.0), area.y.min(0.0));
        Rect::new(
            x,
            y,
            (area.x + area.width).max(width) - x,
            (area.y + area.height).max(height) - y,
        )
    } else {
        Rect::new(0.0, 0.0, width, height)
    };
    let part = |value: f64, from: f64, size: f64| {
        if size > 0.0 {
            (value - from) / size
        } else {
            0.0
        }
    };
    let handle = |p: Point| PathPoint {
        x: part(p.0, bounds.x, bounds.width),
        y: part(p.1, bounds.y, bounds.height),
    };
    let point = |p: Point| {
        let p = handle(p);
        PathPoint {
            x: p.x.clamp(0.0, 1.0),
            y: p.y.clamp(0.0, 1.0),
        }
    };
    let mut contours = contours.into_iter().map(|contour| PathContour {
        start: point(contour.start),
        segments: contour
            .segments
            .into_iter()
            .map(|segment| match segment {
                Segment::Line(end) => PathSegment::LineTo { end: point(end) },
                Segment::Cubic(a, b, end) => PathSegment::CubicTo {
                    control1: handle(a),
                    control2: handle(b),
                    end: point(end),
                },
            })
            .collect(),
        closed: contour.closed,
    });
    let first = contours.next()?;
    let path = PathData {
        start: first.start,
        segments: first.segments,
        closed: first.closed,
        more: contours.collect(),
        even_odd,
    };
    path.is_valid().then_some(Placed { path, bounds })
}

/// The smallest box that holds some outlines.
fn extent(contours: &[Contour]) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let mut add = |(x, y): Point| {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    };
    for contour in contours {
        let mut from = contour.start;
        add(from);
        for segment in &contour.segments {
            match *segment {
                Segment::Line(end) => {
                    add(end);
                    from = end;
                }
                Segment::Cubic(a, b, end) => {
                    add(end);
                    let at = |t: f64| {
                        let u = 1.0 - t;
                        let mix = |p0: f64, p1: f64, p2: f64, p3: f64| {
                            u * u * u * p0
                                + 3.0 * u * u * t * p1
                                + 3.0 * u * t * t * p2
                                + t * t * t * p3
                        };
                        (mix(from.0, a.0, b.0, end.0), mix(from.1, a.1, b.1, end.1))
                    };
                    for t in turns(from.0, a.0, b.0, end.0)
                        .into_iter()
                        .chain(turns(from.1, a.1, b.1, end.1))
                        .flatten()
                    {
                        add(at(t));
                    }
                    from = end;
                }
            }
        }
    }
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// Where one coordinate of a cubic curve stops growing or shrinking.
fn turns(p0: f64, p1: f64, p2: f64, p3: f64) -> [Option<f64>; 2] {
    let a = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
    let b = 2.0 * (p0 - 2.0 * p1 + p2);
    let c = p1 - p0;
    let inside = |t: f64| (t > 0.0 && t < 1.0).then_some(t);
    if a.abs() < 1e-12 {
        return [if b == 0.0 { None } else { inside(-c / b) }, None];
    }
    let under = b * b - 4.0 * a * c;
    if under < 0.0 {
        return [None, None];
    }
    let root = under.sqrt();
    [
        inside((-b + root) / (2.0 * a)),
        inside((-b - root) / (2.0 * a)),
    ]
}

/// SVG path data with the commands Figma writes: M, L, H, V, C, Q and Z.
fn parse(data: &str) -> Option<Vec<Contour>> {
    let mut contours: Vec<Contour> = Vec::new();
    let mut rest = data;
    let mut at: Point = (0.0, 0.0);
    let mut command = None;
    // A contour that only moved draws nothing.
    let mut open: Option<Contour> = None;
    let finish = |open: &mut Option<Contour>, contours: &mut Vec<Contour>| {
        if let Some(contour) = open.take()
            && !contour.segments.is_empty()
        {
            contours.push(contour);
        }
    };
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        let Some(next) = rest.chars().next() else {
            break;
        };
        if next.is_ascii_alphabetic() {
            command = Some(next);
            rest = &rest[1..];
            if next.eq_ignore_ascii_case(&'z') {
                if let Some(contour) = &mut open {
                    contour.closed = true;
                    at = contour.start;
                }
                finish(&mut open, &mut contours);
                command = None;
                continue;
            }
        }
        let command = command.as_mut()?;
        let relative = command.is_ascii_lowercase();
        let base = if relative { at } else { (0.0, 0.0) };
        let mut point = || Some((base.0 + number(&mut rest)?, base.1 + number(&mut rest)?));
        let segment = match command.to_ascii_uppercase() {
            'M' => {
                at = point()?;
                finish(&mut open, &mut contours);
                open = Some(Contour {
                    start: at,
                    segments: Vec::new(),
                    closed: false,
                });
                // More pairs after a move are lines.
                *command = if relative { 'l' } else { 'L' };
                continue;
            }
            'L' => Segment::Line(point()?),
            'H' => Segment::Line((base.0 + number(&mut rest)?, at.1)),
            'V' => Segment::Line((at.0, base.1 + number(&mut rest)?)),
            'C' => Segment::Cubic(point()?, point()?, point()?),
            'Q' => {
                let (control, end) = (point()?, point()?);
                let toward = |from: Point| {
                    (
                        from.0 + (control.0 - from.0) * 2.0 / 3.0,
                        from.1 + (control.1 - from.1) * 2.0 / 3.0,
                    )
                };
                Segment::Cubic(toward(at), toward(end), end)
            }
            _ => return None,
        };
        let from = at;
        at = match segment {
            Segment::Line(end) | Segment::Cubic(_, _, end) => end,
        };
        // Drawing after a close starts again from the same point.
        open.get_or_insert_with(|| Contour {
            start: from,
            segments: Vec::new(),
            closed: false,
        })
        .segments
        .push(segment);
    }
    finish(&mut open, &mut contours);
    Some(contours)
}

/// Take one number from the start of some path data.
fn number(rest: &mut &str) -> Option<f64> {
    let text = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    let bytes = text.as_bytes();
    let mut end = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let mut dot = false;
    while let Some(byte) = bytes.get(end) {
        match byte {
            b'0'..=b'9' => end += 1,
            b'.' if !dot => {
                dot = true;
                end += 1;
            }
            b'e' | b'E' => {
                end += 1 + usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
                while bytes.get(end).is_some_and(u8::is_ascii_digit) {
                    end += 1;
                }
                break;
            }
            _ => break,
        }
    }
    let value: f64 = text.get(..end)?.parse().ok()?;
    *rest = &text[end..];
    value.is_finite().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(data: &str, turn: Turn, size: (f64, f64)) -> Placed {
        place(&[data], false, turn, None, size).expect("valid data")
    }

    #[test]
    fn commands_become_normalized_segments() {
        let path = placed("M0 0H10V5l-10 0zM2-1e0 L4,1", Turn::NONE, (10.0, 5.0)).path;
        assert!(path.closed);
        assert_eq!(path.segments.len(), 3);
        assert_eq!(path.more.len(), 1);
        assert!(!path.more[0].closed);
        assert!(place(&["M 0 0 A 1 1"], false, Turn::NONE, None, (1.0, 1.0)).is_none());
        assert!(place(&["M 1 1"], false, Turn::NONE, None, (1.0, 1.0)).is_none());
        assert!(place(&["ñ"], false, Turn::NONE, None, (1.0, 1.0)).is_none());
    }

    #[test]
    fn a_flat_line_keeps_its_bounds() {
        let line = placed("M 0 0 L 8 0", Turn::NONE, (8.0, 0.0));
        assert_eq!(line.bounds, Rect::new(0.0, 0.0, 8.0, 0.0));
        assert!(line.path.is_valid());
    }

    #[test]
    fn half_a_turn_reverses_an_arrow() {
        let half = Turn::rotation(-std::f64::consts::PI);
        let arrow = placed("M 0 0 L 4 2 L 0 4", half, (4.0, 4.0));
        assert!((arrow.path.start.x - 1.0).abs() < 1e-9);
        assert!((arrow.path.start.y - 1.0).abs() < 1e-9);
        let PathSegment::LineTo { end } = arrow.path.segments[0] else {
            panic!("a line")
        };
        assert!(end.x.abs() < 1e-9 && (end.y - 0.5).abs() < 1e-9);
        let quarter = Turn::rotation(std::f64::consts::FRAC_PI_2);
        assert!(quarter.after(quarter).after(half).is_none());
    }

    #[test]
    fn an_outline_that_sticks_out_grows_the_layer() {
        let outline = placed("M -1 -1 L 5 -1 L 5 1 L -1 1 Z", Turn::NONE, (4.0, 0.0));
        assert_eq!(outline.bounds, Rect::new(-1.0, -1.0, 6.0, 2.0));
    }
}
