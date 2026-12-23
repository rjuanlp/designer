//! Writes a display list as SVG, with the layers in groups under their names.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fmt::Write as _,
    io::Cursor,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use designer_core::{
    Color, Gradient, GradientKind, ImageFormat, Node, NodeId, NodeKind, Page, Rect, Turn,
    effects::grown,
};
use vello::kurbo::{Affine, BezPath, PathEl};

use crate::{
    RenderContext,
    document::{Clip, DrawItem, ShadowPlace, Shape, outline, shape_rule, stroke_outline},
    effects::{Finish, Picture},
    export::{Assets, Note, Subject},
};

/// Longest side of the picture that stands for an angular gradient.
const GRADIENT_SIDE: f64 = 512.0;

/// The groups that the layers of a subject are in.
#[derive(Default)]
pub(crate) struct Layers {
    known: HashMap<NodeId, Layer>,
}

struct Layer {
    name: String,
    /// The layers it is in, outermost first, and whether each one clips.
    inside: Vec<(NodeId, bool)>,
    holds: bool,
}

impl Layers {
    pub(crate) fn new(page: &Page, only: Option<NodeId>) -> Self {
        let mut layers = Self::default();
        match only {
            Some(id) => (page.node(id).into_iter()).for_each(|node| layers.add(node, &mut vec![])),
            None => (page.nodes.iter()).for_each(|node| layers.add(node, &mut vec![])),
        }
        layers
    }

    fn add(&mut self, node: &Node, inside: &mut Vec<(NodeId, bool)>) {
        let layer = Layer {
            name: node.name.clone(),
            inside: inside.clone(),
            holds: !node.children.is_empty(),
        };
        self.known.insert(node.id, layer);
        let clips = matches!(node.kind, NodeKind::Frame { clips_content, .. } if clips_content);
        inside.push((node.id, clips));
        for child in &node.children {
            self.add(child, inside);
        }
        inside.pop();
    }
}

/// A group that is open.
#[derive(Clone, PartialEq)]
enum Group {
    Layer(NodeId),
    Clip(Clip),
}

pub(crate) struct Writer<'a> {
    subject: &'a Subject,
    assets: &'a Assets,
    editable_text: bool,
    context: &'a mut RenderContext,
    /// Coordinates start at the corner of the subject.
    shift: (f64, f64),
    /// Decimals of the coordinates: small drawings are seen larger.
    decimals: usize,
    body: String,
    definitions: String,
    /// Definitions by their content, so that none is written twice.
    defined: HashMap<String, String>,
    names: HashSet<String>,
    named: HashSet<NodeId>,
    fonts: BTreeSet<String>,
    notes: BTreeSet<Note>,
}

impl<'a> Writer<'a> {
    pub(crate) fn new(
        subject: &'a Subject,
        assets: &'a Assets,
        editable_text: bool,
        context: &'a mut RenderContext,
    ) -> Self {
        let longest = subject.area.width.max(subject.area.height);
        Self {
            subject,
            assets,
            editable_text,
            context,
            shift: (-subject.area.x, -subject.area.y),
            decimals: if longest < 256.0 { 5 } else { 3 },
            body: String::new(),
            definitions: String::new(),
            defined: HashMap::new(),
            names: HashSet::new(),
            named: HashSet::new(),
            fonts: BTreeSet::new(),
            notes: BTreeSet::new(),
        }
    }

    pub(crate) fn write(mut self) -> (String, Vec<Note>) {
        let subject = self.subject;
        let (width, height) = (
            self.number(subject.area.width),
            self.number(subject.area.height),
        );
        if let Some(background) = subject.background.filter(|color| color.a > 0) {
            let _ = writeln!(
                self.body,
                "<rect width=\"{width}\" height=\"{height}\"{}/>",
                paint("fill", background)
            );
        }
        self.items(&subject.items, true);
        let mut file = format!(
            concat!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" ",
                "xmlns:xlink=\"http://www.w3.org/1999/xlink\" ",
                "width=\"{0}\" height=\"{1}\" viewBox=\"0 0 {0} {1}\" fill=\"none\">\n"
            ),
            width, height
        );
        if !self.definitions.is_empty() {
            let _ = write!(file, "<defs>\n{}</defs>\n", self.definitions);
        }
        file.push_str(&self.body);
        file.push_str("</svg>\n");
        if !self.fonts.is_empty() {
            let fonts = self.fonts.into_iter().collect();
            self.notes.insert(Note::NeedsFonts(fonts));
        }
        (file, self.notes.into_iter().collect())
    }

    // Small pieces.

    fn number(&self, value: f64) -> String {
        number(value, self.decimals)
    }

    /// The name of a definition, written the first time it is needed. `{}` in
    /// `content` is its place.
    fn define(&mut self, content: String) -> String {
        if let Some(name) = self.defined.get(&content) {
            return name.clone();
        }
        let name = format!("_{}", self.defined.len() + 1);
        let _ = writeln!(
            self.definitions,
            "{}",
            content.replacen("{}", &format!("id=\"{name}\""), 1)
        );
        self.defined.insert(content, name.clone());
        name
    }

    /// The name of a layer as an attribute, without repeating any.
    fn name(&mut self, node: NodeId) -> String {
        let Some(layer) = self.subject.layers.known.get(&node) else {
            return String::new();
        };
        if !self.named.insert(node) {
            return String::new();
        }
        // Names that start with a low line are those of the definitions.
        let wanted = layer.name.trim().trim_start_matches('_');
        let wanted = if wanted.is_empty() { "layer" } else { wanted };
        let mut name = wanted.to_owned();
        let mut copy = 2;
        while !self.names.insert(name.clone()) {
            name = format!("{wanted} {copy}");
            copy += 1;
        }
        format!(" id=\"{}\"", escaped(&name))
    }

    fn path(&self, path: &BezPath) -> String {
        let (dx, dy) = self.shift;
        let mut data = String::new();
        let mut put = |letter: char, points: &[vello::kurbo::Point]| {
            data.push(letter);
            for (index, point) in points.iter().enumerate() {
                if index > 0 {
                    data.push(' ');
                }
                data.push_str(&number(point.x + dx, self.decimals));
                data.push(' ');
                data.push_str(&number(point.y + dy, self.decimals));
            }
        };
        for element in path.elements() {
            match *element {
                PathEl::MoveTo(to) => put('M', &[to]),
                PathEl::LineTo(to) => put('L', &[to]),
                PathEl::QuadTo(a, to) => put('Q', &[a, to]),
                PathEl::CurveTo(a, b, to) => put('C', &[a, b, to]),
                PathEl::ClosePath => put('Z', &[]),
            }
        }
        data
    }

    fn rect(&self, bounds: Rect) -> String {
        format!(
            " x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"",
            self.number(bounds.x + self.shift.0),
            self.number(bounds.y + self.shift.1),
            self.number(bounds.width.max(0.0)),
            self.number(bounds.height.max(0.0)),
        )
    }

    /// The element of a shape, without its end, so that it can be painted.
    fn shape(&self, shape: &Shape, bounds: Rect) -> String {
        match shape {
            Shape::Rectangle { corner_radius } | Shape::Image { corner_radius, .. } => {
                let radius = corner_radius.min(bounds.width.min(bounds.height) / 2.0);
                let round = if radius > 0.0 {
                    format!(" rx=\"{}\"", self.number(radius))
                } else {
                    String::new()
                };
                format!("<rect{}{round}", self.rect(bounds))
            }
            Shape::Ellipse => format!(
                "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\"",
                self.number(bounds.x + bounds.width / 2.0 + self.shift.0),
                self.number(bounds.y + bounds.height / 2.0 + self.shift.1),
                self.number(bounds.width / 2.0),
                self.number(bounds.height / 2.0),
            ),
            Shape::Path(_) => format!("<path d=\"{}\"", self.path(&outline(shape, bounds))),
            Shape::Text { .. } | Shape::BoxShadow { .. } | Shape::Effect { .. } => {
                format!("<rect{}", self.rect(bounds))
            }
        }
    }

    fn clip(&mut self, shape: &Shape, bounds: Rect, turn: Turn) -> String {
        let rule = match shape_rule(shape) {
            vello::peniko::Fill::EvenOdd => " clip-rule=\"evenodd\"",
            vello::peniko::Fill::NonZero => "",
        };
        let shape = self.shape(shape, bounds);
        let turn = self.turn(turn);
        self.define(format!("<clipPath {{}}>{shape}{rule}{turn}/></clipPath>"))
    }

    /// The attribute that turns an element, if it is turned.
    fn turn(&self, turn: Turn) -> String {
        if turn.is_none() {
            return String::new();
        }
        let turn = turn.translated(self.shift.0, self.shift.1);
        format!(" transform=\"{}\"", matrix(crate::document::affine(turn)))
    }

    /// A filter over an area of the page.
    fn filter(&mut self, area: Rect, steps: &str) -> String {
        self.notes.insert(Note::Filters);
        let area = self.rect(area);
        self.define(format!(
            concat!(
                "<filter {{}}{} filterUnits=\"userSpaceOnUse\" ",
                "color-interpolation-filters=\"sRGB\">{}</filter>"
            ),
            area, steps
        ))
    }

    fn blur(&mut self, area: Rect, deviation: f64) -> String {
        let deviation = self.number(deviation);
        self.filter(
            area,
            &format!("<feGaussianBlur stdDeviation=\"{deviation}\"/>"),
        )
    }

    // Groups.

    /// The groups an item goes in. Items of a picture have no names.
    fn wanted(&self, item: &DrawItem, named: bool) -> Vec<Group> {
        let clips = || item.clips.iter().copied().map(Group::Clip).collect();
        let Some(layer) = (self.subject.layers.known.get(&item.node)).filter(|_| named) else {
            return clips();
        };
        // Each clip belongs to one of the layers it is in, in the same order.
        if layer.inside.iter().filter(|(_, clips)| *clips).count() != item.clips.len() {
            return clips();
        }
        let mut rest = item.clips.iter().copied();
        let mut groups = Vec::new();
        for (node, clips) in &layer.inside {
            groups.push(Group::Layer(*node));
            groups.extend(clips.then(|| rest.next()).flatten().map(Group::Clip));
        }
        if layer.holds {
            groups.push(Group::Layer(item.node));
        }
        groups
    }

    fn items(&mut self, items: &[DrawItem], named: bool) {
        let mut open: Vec<Group> = Vec::new();
        for item in items {
            let wanted = self.wanted(item, named);
            let shared = open.iter().zip(&wanted).take_while(|(a, b)| a == b).count();
            for _ in open.drain(shared..) {
                self.body.push_str("</g>\n");
            }
            for group in &wanted[shared..] {
                match group {
                    Group::Layer(node) => {
                        let name = self.name(*node);
                        let _ = writeln!(self.body, "<g{name}>");
                    }
                    Group::Clip(clip) => {
                        let shape = Shape::Rectangle {
                            corner_radius: clip.corner_radius,
                        };
                        let clip = self.clip(&shape, clip.bounds, clip.turn);
                        let _ = writeln!(self.body, "<g clip-path=\"url(#{clip})\">");
                    }
                }
            }
            open = wanted;
            if item.turn.is_none() {
                self.item(item, named);
                continue;
            }
            let turn = self.turn(item.turn);
            let _ = writeln!(self.body, "<g{turn}>");
            self.item(item, named);
            self.body.push_str("</g>\n");
        }
        for _ in open {
            self.body.push_str("</g>\n");
        }
    }

    // What is painted.

    fn item(&mut self, item: &DrawItem, named: bool) {
        match &item.shape {
            Shape::BoxShadow { .. } => return self.box_shadow(item),
            Shape::Effect { picture, within } => {
                return self.picture(item, picture, within.as_deref());
            }
            _ => {}
        }
        let name = if named {
            self.name(item.node)
        } else {
            String::new()
        };
        if let Some(width) = item.stroke_width {
            return self.stroke(item, width, &name);
        }
        match &item.shape {
            Shape::Image {
                asset, scale_mode, ..
            } => {
                let clip = self.clip(&item.shape, item.bounds, Turn::NONE);
                let Some(found) = self.assets.get(asset) else {
                    return;
                };
                let (width, height) = (found.width, found.height);
                let format = match found.format {
                    ImageFormat::Png => "png",
                    ImageFormat::Jpeg => "jpeg",
                };
                let data = STANDARD.encode(&found.data);
                let image = self.define(format!(
                    concat!(
                        "<image {{}} width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" ",
                        "xlink:href=\"data:image/{};base64,{}\"/>"
                    ),
                    width, height, format, data
                ));
                let place = crate::images::placement(item.bounds, width, height, *scale_mode);
                let place = Affine::translate((place.x + self.shift.0, place.y + self.shift.1))
                    * Affine::scale_non_uniform(
                        place.width / f64::from(width),
                        place.height / f64::from(height),
                    );
                let _ = writeln!(
                    self.body,
                    "<g{name} clip-path=\"url(#{clip})\"{}><use xlink:href=\"#{image}\" transform=\"{}\"/></g>",
                    opacity(item.fill.a),
                    matrix(place),
                );
            }
            Shape::Text { .. } => self.text(item, &name),
            shape => {
                let rule = match shape_rule(shape) {
                    vello::peniko::Fill::EvenOdd => " fill-rule=\"evenodd\"",
                    vello::peniko::Fill::NonZero => "",
                };
                let element = format!("{}{rule}", self.shape(shape, item.bounds));
                self.filled(item, &name, &element, "/>");
            }
        }
    }

    /// Paint an element that lacks its end with the fill of an item.
    fn filled(&mut self, item: &DrawItem, name: &str, element: &str, end: &str) {
        let (tag, rest) = element.split_at(element.find(' ').unwrap_or(element.len()));
        let fill = match &item.gradient {
            None => paint("fill", item.fill),
            Some(gradient) => match self.gradient(gradient, item.bounds) {
                Some(name) => format!(" fill=\"url(#{name})\""),
                None => {
                    // SVG lacks these: a picture seen through the shape.
                    let clip = self.define(format!("<clipPath {{}}>{element}{end}</clipPath>"));
                    let picture = self.gradient_picture(gradient, item.bounds);
                    let _ = writeln!(
                        self.body,
                        "<g{name} clip-path=\"url(#{clip})\">{picture}</g>",
                    );
                    return;
                }
            },
        };
        let _ = writeln!(self.body, "{tag}{name}{rest}{fill}{end}");
    }

    fn stroke(&mut self, item: &DrawItem, width: f64, name: &str) {
        let (mut cap, square) = match &item.shape {
            Shape::Path(path) if path.contours().any(|(.., closed)| !closed) => ("round", false),
            Shape::Rectangle { corner_radius } => ("", *corner_radius == 0.0),
            _ => ("", false),
        };
        let element = if item.stroke_sides.is_all() {
            self.shape(&item.shape, item.bounds)
        } else {
            if square {
                cap = "square";
            }
            let lines = stroke_outline(&item.shape, item.bounds, item.stroke_sides);
            format!("<path d=\"{}\"", self.path(&lines))
        };
        let (tag, rest) = element.split_at(element.find(' ').unwrap_or(element.len()));
        let cap = if cap.is_empty() {
            String::new()
        } else {
            format!(" stroke-linecap=\"{cap}\"")
        };
        let _ = writeln!(
            self.body,
            "{tag}{name}{rest}{} stroke-width=\"{}\" stroke-linejoin=\"round\"{cap}/>",
            paint("stroke", item.fill),
            self.number(width),
        );
    }

    fn text(&mut self, item: &DrawItem, name: &str) {
        let Shape::Text { content, style } = &item.shape else {
            return;
        };
        if !self.editable_text {
            if let Some(path) = crate::text::outlines(self.context, content, style, item.bounds) {
                if !path.is_empty() {
                    let element = format!("<path d=\"{}\"", self.path(&path));
                    self.filled(item, name, &element, "/>");
                }
                return;
            }
            self.notes.insert(Note::ColoredLetters);
        }
        self.fonts.insert(style.family.clone());
        let mut lines = String::new();
        for line in crate::text::lines(self.context, content, style, item.bounds.width) {
            let stretched = line.stretched.map_or(String::new(), |width| {
                format!(" textLength=\"{}\"", self.number(width))
            });
            let _ = write!(
                lines,
                "<tspan x=\"{}\" y=\"{}\"{stretched}>{}</tspan>",
                self.number(item.bounds.x + line.x + self.shift.0),
                self.number(item.bounds.y + line.baseline + self.shift.1),
                escaped(&line.text),
            );
        }
        if lines.is_empty() {
            return;
        }
        let mut element = format!(
            "<text xml:space=\"preserve\" font-family=\"{}, sans-serif\" font-size=\"{}\"",
            escaped(&format!("'{}'", style.family.replace('\'', ""))),
            self.number(style.size),
        );
        if style.weight != 400 {
            let _ = write!(element, " font-weight=\"{}\"", style.weight);
        }
        if style.italic {
            element.push_str(" font-style=\"italic\"");
        }
        if style.letter_spacing != 0.0 {
            let _ = write!(
                element,
                " letter-spacing=\"{}\"",
                self.number(style.letter_spacing)
            );
        }
        self.filled(item, name, &element, &format!(">{lines}</text>"));
    }

    /// A linear or radial gradient; the others do not exist in SVG.
    fn gradient(&mut self, gradient: &Gradient, bounds: Rect) -> Option<String> {
        let center = (
            bounds.x + bounds.width / 2.0 + self.shift.0,
            bounds.y + bounds.height / 2.0 + self.shift.1,
        );
        let (tag, place) = match gradient.kind {
            GradientKind::Linear => {
                let (sin, cos) = gradient.angle.to_radians().sin_cos();
                let half = (bounds.width / 2.0 * cos).abs() + (bounds.height / 2.0 * sin).abs();
                let place = format!(
                    " x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"",
                    self.number(center.0 - cos * half),
                    self.number(center.1 - sin * half),
                    self.number(center.0 + cos * half),
                    self.number(center.1 + sin * half),
                );
                ("linearGradient", place)
            }
            GradientKind::Radial => {
                let place = Affine::translate(center)
                    * Affine::scale_non_uniform(bounds.width / 2.0, bounds.height / 2.0);
                let place = format!(
                    " cx=\"0\" cy=\"0\" r=\"1\" gradientTransform=\"{}\"",
                    matrix(place)
                );
                ("radialGradient", place)
            }
            GradientKind::Angular | GradientKind::Free => return None,
        };
        let mut stops = String::new();
        for stop in &gradient.stops {
            let _ = write!(
                stops,
                "<stop offset=\"{}\"{}/>",
                number(stop.position, 5),
                paint("stop-color", stop.color).replace("stop-color-opacity", "stop-opacity"),
            );
        }
        Some(self.define(format!(
            "<{tag} {{}} gradientUnits=\"userSpaceOnUse\"{place}>{stops}</{tag}>"
        )))
    }

    fn gradient_picture(&mut self, gradient: &Gradient, bounds: Rect) -> String {
        self.notes.insert(Note::PictureGradient);
        let file = gradient_png(gradient, bounds);
        format!(
            "<image{} preserveAspectRatio=\"none\" xlink:href=\"data:image/png;base64,{}\"/>",
            self.rect(bounds),
            STANDARD.encode(file)
        )
    }

    fn box_shadow(&mut self, item: &DrawItem) {
        let Shape::BoxShadow {
            corner_radius,
            deviation,
            caster,
            caster_radius,
            place,
        } = &item.shape
        else {
            return;
        };
        let (shadow, box_shape) = (
            Shape::Rectangle {
                corner_radius: *corner_radius,
            },
            Shape::Rectangle {
                corner_radius: *caster_radius,
            },
        );
        let reach = deviation * 3.0;
        let fill = paint("fill", item.fill);
        let around = grown(item.bounds, reach + 1.0);
        if *place == ShadowPlace::Inside {
            // Everything but the light that comes through the opening.
            let clip = self.clip(&box_shape, *caster, Turn::NONE);
            let outside = grown(crate::effects::union(*caster, item.bounds), reach + 1.0);
            let mut dark = outline(&Shape::Rectangle { corner_radius: 0.0 }, outside);
            if item.bounds.width > 0.0 && item.bounds.height > 0.0 {
                dark.extend(outline(&shadow, item.bounds));
            }
            let filter = self.filtered(grown(outside, reach), *deviation);
            let dark = self.path(&dark);
            let _ = writeln!(
                self.body,
                "<g clip-path=\"url(#{clip})\"><path d=\"{dark}\" fill-rule=\"evenodd\"{fill}{filter}/></g>",
            );
            return;
        }
        let filter = self.filtered(around, *deviation);
        let shape = self.shape(&shadow, item.bounds);
        if *place == ShadowPlace::Behind {
            let _ = writeln!(self.body, "{shape}{fill}{filter}/>");
            return;
        }
        let mut free = outline(
            &Shape::Rectangle { corner_radius: 0.0 },
            crate::effects::union(around, grown(*caster, 1.0)),
        );
        free.extend(outline(&box_shape, *caster));
        let free = self.path(&free);
        let clip = self.define(format!(
            "<clipPath {{}}><path d=\"{free}\" clip-rule=\"evenodd\"/></clipPath>"
        ));
        let _ = writeln!(
            self.body,
            "<g clip-path=\"url(#{clip})\">{shape}{fill}{filter}/></g>"
        );
    }

    /// The attribute of a blur, if there is any.
    fn filtered(&mut self, area: Rect, deviation: f64) -> String {
        if deviation <= 0.0 {
            return String::new();
        }
        format!(" filter=\"url(#{})\"", self.blur(area, deviation))
    }

    /// Items out of focus, or their shadow.
    fn picture(&mut self, item: &DrawItem, picture: &Picture, within: Option<&(Shape, Rect)>) {
        // The picture has its own coordinates.
        let (x, y) = (
            item.bounds.x - picture.area.x,
            item.bounds.y - picture.area.y,
        );
        let source = picture.source.translated(x, y);
        let deviation = self.number(picture.deviation);
        let soft = |offset: (f64, f64), color: Color, decimals: usize| {
            format!(
                concat!(
                    "<feGaussianBlur in=\"SourceAlpha\" stdDeviation=\"{}\"/>",
                    "<feOffset dx=\"{}\" dy=\"{}\" result=\"soft\"/><feFlood{}/>"
                ),
                deviation,
                number(offset.0, decimals),
                number(offset.1, decimals),
                paint("flood-color", color).replace("flood-color-opacity", "flood-opacity"),
            )
        };
        let everything = crate::effects::union(source, item.bounds);
        let filter = match picture.finish {
            Finish::Plain if picture.deviation <= 0.0 => None,
            Finish::Plain => Some(self.blur(source, picture.deviation)),
            Finish::Shadow {
                color,
                offset,
                around,
            } => {
                let mut steps = soft(offset, color, self.decimals);
                steps.push_str("<feComposite operator=\"in\" in2=\"soft\"/>");
                if around {
                    steps.push_str("<feComposite operator=\"out\" in2=\"SourceAlpha\"/>");
                }
                Some(self.filter(everything, &steps))
            }
            Finish::Inside {
                color,
                offset,
                masked,
            } => {
                let mut steps = soft(offset, color, self.decimals);
                steps.push_str("<feComposite operator=\"out\" in2=\"soft\"/>");
                if masked {
                    steps.push_str("<feComposite operator=\"in\" in2=\"SourceAlpha\"/>");
                }
                Some(self.filter(everything, &steps))
            }
        };
        let clip = within.map(|(shape, bounds)| self.clip(shape, *bounds, Turn::NONE));
        let clip = clip.map_or(String::new(), |clip| format!(" clip-path=\"url(#{clip})\""));
        let filter = filter.map_or(String::new(), |name| format!(" filter=\"url(#{name})\""));
        let _ = writeln!(self.body, "<g{clip}{}><g{filter}>", opacity(item.fill.a));
        if let Some(base) = picture.base {
            let _ = writeln!(
                self.body,
                "<rect{}{}/>",
                self.rect(source),
                paint("fill", Color { a: 255, ..base })
            );
        }
        let items: Vec<_> = (picture.items.iter())
            .map(|item| item.translated(x, y))
            .collect();
        self.items(&items, false);
        self.body.push_str("</g></g>\n");
    }
}

/// A picture of a gradient that files with shapes have no name for.
pub(crate) fn gradient_png(gradient: &Gradient, bounds: Rect) -> Vec<u8> {
    let longest = bounds.width.max(bounds.height).max(1.0);
    let side = |length: f64| match gradient.kind {
        GradientKind::Free => crate::images::FREE_GRADIENT_SIDE,
        _ => ((length / longest * GRADIENT_SIDE).ceil() as u32).max(1),
    };
    let size = (side(bounds.width), side(bounds.height));
    let picture = image::RgbaImage::from_fn(size.0, size.1, |x, y| {
        let place = |pixel: u32, side: u32| (f64::from(pixel) + 0.5) / f64::from(side);
        let (x, y) = (place(x, size.0), place(y, size.1));
        let color = gradient.color_in(x, y, bounds.width, bounds.height);
        image::Rgba([color.r, color.g, color.b, color.a])
    });
    let mut file = Cursor::new(Vec::new());
    // Writing to memory does not fail.
    let _ = image::DynamicImage::ImageRgba8(picture).write_to(&mut file, image::ImageFormat::Png);
    file.into_inner()
}

/// A number with a few decimals and no zeros at its end.
fn number(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

fn matrix(place: Affine) -> String {
    let parts = place.as_coeffs().map(|value| number(value, 6));
    format!("matrix({})", parts.join(" "))
}

/// The attributes of a color.
fn paint(attribute: &str, color: Color) -> String {
    let mut text = format!(" {attribute}=\"{}\"", color.hex());
    if color.a < 255 {
        let alpha = number(f64::from(color.a) / 255.0, 4);
        let _ = write!(text, " {attribute}-opacity=\"{alpha}\"");
    }
    text
}

fn opacity(alpha: u8) -> String {
    if alpha == 255 {
        return String::new();
    }
    format!(" opacity=\"{}\"", number(f64::from(alpha) / 255.0, 4))
}

/// Text that may go in an attribute or an element.
fn escaped(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => safe.push_str("&amp;"),
            '<' => safe.push_str("&lt;"),
            '>' => safe.push_str("&gt;"),
            '"' => safe.push_str("&quot;"),
            // XML has no place for these.
            letter if letter.is_control() && letter != '\t' => safe.push(' '),
            letter => safe.push(letter),
        }
    }
    safe
}
