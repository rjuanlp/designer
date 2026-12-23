//! Reader of Figma's own `.fig` files.
//!
//! The format is not documented. A `.fig` is a ZIP with the pictures and a
//! `canvas.fig`, which holds a schema and one message with every layer as a
//! flat list (see [`crate::figma_kiwi`]). This module turns that message into
//! the tree that [`crate::import`] reads from structured JSON, so both kinds
//! of file share the importer, its limits and its loss report.
//!
//! Instances are stored without their layers: they are built here from the
//! main component, what the instance changes and the sizes Figma computed.

use std::{
    collections::{BTreeSet, HashMap},
    fmt::Write as _,
    fs::File,
    io::{BufReader, Read, Seek},
};

use serde_json::{Map, Value, json};

use crate::{
    figma_kiwi::{KiwiError, Schema, unhex},
    import::{ImportError, MAX_IMPORT_NODES},
    language::pick,
};

/// Start of the message of a design file.
const MAGIC: &[u8] = b"fig-kiwi";
/// Largest message, compressed and once decompressed.
const MAX_PACKED_BYTES: u64 = 64 * 1024 * 1024;
const MAX_MESSAGE_BYTES: u64 = 256 * 1024 * 1024;
/// Deepest layer, as deep as structured JSON can be read.
const MAX_LAYER_DEPTH: usize = 60;

type Fields = Map<String, Value>;

/// The pictures packed in a `.fig`, read when they are needed.
pub(crate) struct PackedPictures(zip::ZipArchive<BufReader<File>>);

impl PackedPictures {
    /// The picture called `reference`, up to `limit` bytes.
    pub fn read(&mut self, reference: &str, limit: u64) -> Option<Vec<u8>> {
        let file = self.0.by_name(&format!("images/{reference}")).ok()?;
        let mut bytes = Vec::new();
        file.take(limit).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    }
}

/// Whether a file starts like a `.fig`.
pub(crate) fn is_fig(start: &[u8]) -> bool {
    start.starts_with(b"PK\x03\x04") || start.starts_with(b"fig-")
}

/// Read a `.fig` as the JSON tree the importer takes, and its pictures.
pub(crate) fn open(file: File) -> Result<(Value, Option<PackedPictures>), ImportError> {
    let mut file = BufReader::new(file);
    let mut start = [0; 4];
    file.read_exact(&mut start)?;
    file.rewind()?;
    if start != *b"PK\x03\x04" {
        return Ok((translate(&limited(file, MAX_PACKED_BYTES)?, None)?, None));
    }
    let mut archive = zip::ZipArchive::new(file).map_err(|_| damaged())?;
    let name = archive
        .by_name("meta.json")
        .ok()
        .and_then(|meta| serde_json::from_reader::<_, Value>(meta.take(1 << 20)).ok())
        .and_then(|meta| meta["file_name"].as_str().map(str::to_owned));
    let canvas = archive.by_name("canvas.fig").map_err(|_| not_design())?;
    let bytes = limited(canvas, MAX_PACKED_BYTES)?;
    Ok((translate(&bytes, name)?, Some(PackedPictures(archive))))
}

fn limited(source: impl Read, limit: u64) -> Result<Vec<u8>, ImportError> {
    let mut bytes = Vec::new();
    source.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(ImportError::TooLarge("file"));
    }
    Ok(bytes)
}

fn damaged() -> ImportError {
    ImportError::InvalidFig(pick(
        "el archivo .fig está dañado o usa una versión que Designer no conoce",
        "the .fig file is damaged or uses a version that Designer does not know",
    ))
}

fn not_design() -> ImportError {
    ImportError::InvalidFig(pick(
        "no es un archivo de diseño de Figma; los de FigJam y Slides no se pueden importar",
        "it is not a Figma design file; those of FigJam and Slides cannot be imported",
    ))
}

impl From<KiwiError> for ImportError {
    fn from(error: KiwiError) -> Self {
        match error {
            KiwiError::Damaged => damaged(),
            KiwiError::TooLarge => Self::TooLarge("content"),
        }
    }
}

/// One of the compressed parts of the message, which `rest` starts with.
fn part(rest: &mut &[u8]) -> Result<Vec<u8>, ImportError> {
    let (length, after) = rest.split_first_chunk::<4>().ok_or_else(damaged)?;
    let (packed, after) = usize::try_from(u32::from_le_bytes(*length))
        .ok()
        .and_then(|length| after.split_at_checked(length))
        .ok_or_else(damaged)?;
    *rest = after;
    let read = if packed.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        let decoder = ruzstd::decoding::StreamingDecoder::new(packed).map_err(|_| damaged())?;
        limited(decoder, MAX_MESSAGE_BYTES)
    } else {
        limited(flate2::read::DeflateDecoder::new(packed), MAX_MESSAGE_BYTES)
    };
    read.map_err(|error| match error {
        ImportError::Io(_) => damaged(),
        other => other,
    })
}

fn translate(bytes: &[u8], name: Option<String>) -> Result<Value, ImportError> {
    let Some(rest) = bytes.strip_prefix(MAGIC) else {
        return Err(if bytes.starts_with(b"fig-") {
            not_design()
        } else {
            damaged()
        });
    };
    let mut rest = rest.get(4..).ok_or_else(damaged)?;
    let schema = Schema::read(&part(&mut rest)?, wanted)?;
    let message = schema.decode("Message", &part(&mut rest)?)?;
    Scene::new(message)?.document(name)
}

/// The fields that matter; the rest of a file is mostly data Figma derives.
fn wanted(type_name: &str, field: &str) -> bool {
    match type_name {
        "Message" => matches!(field, "nodeChanges" | "blobs"),
        "NodeChange" => {
            matches!(
                field,
                "guid"
                    | "phase"
                    | "parentIndex"
                    | "type"
                    | "name"
                    | "key"
                    | "styleID"
                    | "guidPath"
                    | "overrideKey"
                    | "overriddenSymbolID"
                    | "isStateGroup"
                    | "internalOnly"
                    | "isPageDivider"
                    | "resizeToFit"
                    | "sectionContentsHidden"
                    | "locked"
                    | "mask"
                    | "prototypeInteractions"
                    | "effects"
                    | "arcData"
                    | "vectorData"
                    | "dashPattern"
                    | "backgroundColor"
                    | "symbolData"
                    | "derivedSymbolData"
                    | "derivedTextData"
                    | "componentPropDefs"
                    | "componentPropRefs"
                    | "componentPropAssignments"
                    | "variableDataValues"
                    | "variableSetID"
                    | "variableSetModes"
                    | "variableModeBySetMap"
                    | "horizontalConstraint"
                    | "verticalConstraint"
                    | "stackPositioning"
                    | "stackChildPrimaryGrow"
                    | "stackChildAlignSelf"
                    | "textData"
                    | "textAutoResize"
                    | "textAlignHorizontal"
                    | "transform"
                    | "visible"
                    | "opacity"
                    | "blendMode"
            ) || LOOK.contains(&field)
                || TEXT_LOOK.contains(&field)
        }
        "TextData" => matches!(
            field,
            "characters" | "characterStyleIDs" | "styleOverrideTable"
        ),
        "DerivedTextData" => field == "fontMetaData",
        "FontMetaData" => matches!(field, "key" | "fontWeight" | "fontStyle"),
        "Paint" => matches!(
            field,
            "type"
                | "color"
                | "colorVar"
                | "opacity"
                | "visible"
                | "stops"
                | "stopsVar"
                | "transform"
                | "image"
                | "imageScaleMode"
                | "paintFilter"
        ),
        "PrototypeInteraction" => field == "isDeleted",
        "Effect" => matches!(
            field,
            "type" | "visible" | "color" | "offset" | "radius" | "spread"
        ),
        "ComponentPropAssignment" => field != "legacyDerivedTextData",
        "ComponentPropDef" => matches!(field, "id" | "parentPropDefId"),
        _ => true,
    }
}

/// What a layer looks like: it comes from the new main when an instance is
/// swapped for another.
const LOOK: &[&str] = &[
    "size",
    "fillPaints",
    "strokePaints",
    "styleIdForFill",
    "styleIdForStrokeFill",
    "strokeWeight",
    "strokeAlign",
    "borderStrokeWeightsIndependent",
    "borderTopWeight",
    "borderRightWeight",
    "borderBottomWeight",
    "borderLeftWeight",
    "cornerRadius",
    "rectangleTopLeftCornerRadius",
    "rectangleTopRightCornerRadius",
    "rectangleBottomRightCornerRadius",
    "rectangleBottomLeftCornerRadius",
    "fillGeometry",
    "strokeGeometry",
    "frameMaskDisabled",
    "stackMode",
    "stackSpacing",
    "stackPadding",
    "stackHorizontalPadding",
    "stackVerticalPadding",
    "stackPaddingRight",
    "stackPaddingBottom",
    "stackPrimarySizing",
    "stackCounterSizing",
    "stackPrimaryAlignItems",
    "stackCounterAlignItems",
    "stackWrap",
];

/// What a text style sets.
const TEXT_LOOK: &[&str] = &[
    "fontName",
    "fontSize",
    "lineHeight",
    "letterSpacing",
    "textCase",
    "textDecoration",
    "styleIdForText",
];

const CORNERS: [&str; 4] = [
    "rectangleTopLeftCornerRadius",
    "rectangleTopRightCornerRadius",
    "rectangleBottomRightCornerRadius",
    "rectangleBottomLeftCornerRadius",
];

/// `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Clone, Copy)]
struct Affine {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Affine {
    const NONE: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    fn read(value: &Value) -> Self {
        let cell = |key: &str, plain| value[key].as_f64().unwrap_or(plain);
        Self {
            a: cell("m00", 1.0),
            c: cell("m01", 0.0),
            e: cell("m02", 0.0),
            b: cell("m10", 0.0),
            d: cell("m11", 1.0),
            f: cell("m12", 0.0),
        }
    }

    fn at(self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    /// Whether it does more than move, turn and mirror.
    fn is_slanted(self) -> bool {
        let off = [
            self.a.hypot(self.b) - 1.0,
            self.c.hypot(self.d) - 1.0,
            self.a * self.c + self.b * self.d,
        ];
        off.iter().any(|off| off.abs() > 5e-3)
    }

    /// This one applied after `inner`.
    fn after(self, inner: Self) -> Self {
        let (e, f) = self.at(inner.e, inner.f);
        Self {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e,
            f,
        }
    }
}

/// An instance being built, seen from the layers inside it.
struct Level {
    /// How many instances and layers of the trail are outside it.
    start: usize,
    overrides: HashMap<String, Vec<Fields>>,
    derived: HashMap<String, Fields>,
    /// Values of its component properties.
    properties: HashMap<String, Value>,
}

/// Where a layer is while the tree is built.
#[derive(Clone, Copy)]
struct Place {
    /// Of the frame, group or page that holds it.
    absolute: Affine,
    /// Of the groups between it and the nearest frame.
    group: Affine,
    /// Direction of the auto layout that places it.
    layout: Option<bool>,
    depth: usize,
}

/// Every layer of a file by its identifier.
struct Scene {
    nodes: HashMap<String, Fields>,
    children: HashMap<String, Vec<String>>,
    blobs: Vec<Value>,
    /// Styles, variables and collections by their library key.
    keys: HashMap<String, String>,
    /// Weights of the fonts, by family and style.
    weights: HashMap<(String, String), f64>,
    /// The property that each property of a variant comes from.
    property_parents: HashMap<String, String>,
    /// The first mode of each collection of variables.
    modes: HashMap<String, String>,
}

struct Builder<'a> {
    scene: &'a Scene,
    levels: Vec<Level>,
    /// Identifiers of the instances around the layer: those in the file, and
    /// those that changes are recorded with.
    ids: Vec<String>,
    keys: Vec<String>,
    /// Modes of variables chosen around the layer: collection and mode.
    modes: Vec<(String, String)>,
    count: usize,
    styles: BTreeSet<String>,
}

impl Scene {
    fn new(mut message: Value) -> Result<Self, ImportError> {
        let list = |value: Value| match value {
            Value::Array(list) => list,
            _ => Vec::new(),
        };
        let mut scene = Self {
            nodes: HashMap::new(),
            children: HashMap::new(),
            blobs: list(message["blobs"].take()),
            keys: HashMap::new(),
            weights: HashMap::new(),
            property_parents: HashMap::new(),
            modes: HashMap::new(),
        };
        let mut placed: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for node in list(message["nodeChanges"].take()) {
            let Value::Object(node) = node else { continue };
            let Some(id) = node.get("guid").and_then(Value::as_str) else {
                continue;
            };
            if node.get("phase").and_then(Value::as_str) == Some("REMOVED") {
                continue;
            }
            let id = id.to_owned();
            if let Some(key) = node.get("key").and_then(Value::as_str) {
                scene.keys.insert(key.to_owned(), id.clone());
            }
            let parent = &node.get("parentIndex").unwrap_or(&Value::Null);
            if let Some(parent_id) = parent["guid"].as_str() {
                let position = parent["position"].as_str().unwrap_or_default();
                placed
                    .entry(parent_id.to_owned())
                    .or_default()
                    .push((position.to_owned(), id.clone()));
            }
            for font in items(&node, "derivedTextData", "fontMetaData") {
                if let (Some(family), Some(style), Some(weight)) = (
                    font["key"]["family"].as_str(),
                    font["key"]["style"].as_str(),
                    font["fontWeight"].as_f64(),
                ) {
                    scene
                        .weights
                        .insert((family.to_owned(), style.to_owned()), weight);
                }
            }
            for property in array(node.get("componentPropDefs")) {
                if let (Some(id), Some(parent)) = (
                    property["id"].as_str(),
                    property["parentPropDefId"].as_str(),
                ) && id != parent
                {
                    scene
                        .property_parents
                        .insert(id.to_owned(), parent.to_owned());
                }
            }
            if let Some(mode) = array(node.get("variableSetModes"))
                .iter()
                .min_by_key(|mode| mode["sortPosition"].as_str().unwrap_or_default())
                .and_then(|mode| mode["id"].as_str())
            {
                scene.modes.insert(id.clone(), mode.to_owned());
            }
            scene.nodes.insert(id, node);
        }
        if scene.nodes.is_empty() {
            return Err(damaged());
        }
        for (parent, mut children) in placed {
            children.sort();
            let children = children.into_iter().map(|(_, id)| id).collect();
            scene.children.insert(parent, children);
        }
        Ok(scene)
    }

    fn text(&self, id: &str, key: &str) -> Option<&str> {
        self.nodes.get(id)?.get(key)?.as_str()
    }

    fn children(&self, id: &str) -> &[String] {
        self.children.get(id).map_or(&[], Vec::as_slice)
    }

    /// The style or variable that `reference` names, by its identifier or by
    /// its key in a library.
    fn resolve(&self, reference: &Value) -> Option<&str> {
        if let Some((id, _)) = reference["guid"]
            .as_str()
            .and_then(|id| self.nodes.get_key_value(id))
        {
            return Some(id);
        }
        let key = reference["assetRef"]["key"].as_str()?;
        self.keys.get(key).map(String::as_str)
    }

    fn property_root<'a>(&'a self, mut id: &'a str) -> &'a str {
        for _ in 0..8 {
            match self.property_parents.get(id) {
                Some(parent) => id = parent,
                None => break,
            }
        }
        id
    }

    /// The whole file as the importer takes it.
    fn document(&self, name: Option<String>) -> Result<Value, ImportError> {
        let root = self
            .nodes
            .iter()
            .find(|(_, node)| node.get("type").and_then(Value::as_str) == Some("DOCUMENT"))
            .map(|(id, _)| id.as_str())
            .ok_or_else(damaged)?;
        let mut builder = Builder {
            scene: self,
            levels: Vec::new(),
            ids: Vec::new(),
            keys: Vec::new(),
            modes: Vec::new(),
            count: 0,
            styles: BTreeSet::new(),
        };
        let mut pages = Vec::new();
        for id in self.children(root) {
            let page = &self.nodes[id];
            let set = |key: &str| page.get(key).and_then(Value::as_bool) == Some(true);
            if self.text(id, "type") != Some("CANVAS") || set("internalOnly") {
                continue;
            }
            let modes = builder.enter_modes(page);
            let children = builder.layers(
                id,
                Place {
                    absolute: Affine::NONE,
                    group: Affine::NONE,
                    layout: None,
                    depth: 0,
                },
            )?;
            builder.modes.truncate(modes);
            if set("isPageDivider") && children.is_empty() {
                continue;
            }
            pages.push(json!({
                "id": id,
                "type": "CANVAS",
                "name": page.get("name"),
                "backgroundColor": page.get("backgroundColor"),
                "children": children,
            }));
        }
        let styles: Fields = builder
            .styles
            .iter()
            .map(|id| (id.clone(), json!({"name": self.text(id, "name")})))
            .collect();
        Ok(json!({
            "document": {"name": name, "children": pages},
            "styles": styles,
        }))
    }
}

impl Builder<'_> {
    /// Remember the modes `node` chooses; the count from before is what to
    /// go back to.
    fn enter_modes(&mut self, node: &Fields) -> usize {
        let before = self.modes.len();
        for entry in items(node, "variableModeBySetMap", "entries") {
            if let (Some(set), Some(mode)) = (
                self.scene.resolve(&entry["variableSetID"]),
                entry["variableModeID"].as_str(),
            ) {
                self.modes.push((set.to_owned(), mode.to_owned()));
            }
        }
        before
    }

    fn layers(&mut self, parent: &str, place: Place) -> Result<Vec<Value>, ImportError> {
        let scene = self.scene;
        let mut layers = Vec::new();
        for id in scene.children(parent) {
            // A slice only marks an area to export.
            if scene.text(id, "type") != Some("SLICE") {
                layers.push(self.layer(id, place)?);
            }
        }
        Ok(layers)
    }

    /// The path of a layer from the instance `level`, with either trail.
    fn path(trail: &[String], level: &Level, own: &str) -> String {
        let mut path = String::new();
        for id in &trail[level.start.min(trail.len())..] {
            path.push_str(id);
            path.push(';');
        }
        path + own
    }

    /// The fields of a layer after what the instances around it change.
    fn effective(&self, id: &str) -> Fields {
        let base = &self.scene.nodes[id];
        // Changes and computed sizes are kept apart.
        const SEPARATE: [&str; 1] = ["derivedTextData"];
        let mut node: Fields = base
            .iter()
            .filter(|(key, _)| !SEPARATE.contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        if self.levels.is_empty() {
            return node;
        }
        let key = base.get("overrideKey").and_then(Value::as_str);
        let key = key.unwrap_or(id);
        // From the nearest instance to the one that holds them all.
        let mut changes: Vec<&Fields> = Vec::new();
        let mut derived: Vec<&Fields> = Vec::new();
        for level in self.levels.iter().rev() {
            let by_key = Self::path(&self.keys, level, key);
            let by_id = Self::path(&self.ids, level, id);
            let found = level
                .overrides
                .get(&by_key)
                .or_else(|| level.overrides.get(&by_id));
            changes.extend(found.into_iter().flatten());
            derived.extend(
                level
                    .derived
                    .get(&by_key)
                    .or_else(|| level.derived.get(&by_id)),
            );
        }
        let mut swapped = None;
        if let Some(level) = self.levels.last() {
            for reference in array(base.get("componentPropRefs")) {
                if reference["isDeleted"].as_bool() == Some(true) {
                    continue;
                }
                let Some(value) = reference["defID"]
                    .as_str()
                    .and_then(|id| level.properties.get(self.scene.property_root(id)))
                else {
                    continue;
                };
                match reference["componentPropNodeField"].as_str() {
                    Some("VISIBLE") => {
                        if let Some(visible) = value["boolValue"].as_bool() {
                            node.insert("visible".into(), visible.into());
                        }
                    }
                    Some("TEXT_DATA") => {
                        let text = [&value["textValue"], &value["textDataValue"]]
                            .into_iter()
                            .find(|text| text["characters"].is_string());
                        if let Some(text) = text {
                            node.insert("textData".into(), text.clone());
                        }
                    }
                    Some("OVERRIDDEN_SYMBOL_ID") => {
                        swapped = value["guidValue"]
                            .as_str()
                            .or_else(|| self.scene.resolve(&value["symbolIdValue"]))
                            .or(swapped);
                    }
                    _ => {}
                }
            }
        }
        for change in &changes {
            if let Some(symbol) = change.get("overriddenSymbolID").and_then(Value::as_str) {
                swapped = Some(symbol);
            }
        }
        if let Some(symbol) = swapped.filter(|symbol| Some(*symbol) != symbol_of(base))
            && let Some(main) = self.scene.nodes.get(symbol)
        {
            for field in LOOK {
                match main.get(*field) {
                    Some(value) => node.insert((*field).into(), value.clone()),
                    None => node.remove(*field),
                };
            }
            node.insert("overriddenSymbolID".into(), symbol.into());
        }
        for change in changes {
            overlay(&mut node, change);
        }
        for computed in derived {
            for field in ["size", "transform", "fillGeometry", "strokeGeometry"] {
                if let Some(value) = computed.get(field) {
                    node.insert(field.into(), value.clone());
                }
            }
        }
        node
    }

    /// Take the values of the shared styles a layer uses.
    fn apply_styles(&mut self, node: &mut Fields) -> Fields {
        let scene = self.scene;
        let mut used = Fields::new();
        for (reference, slot, own, theirs) in [
            ("styleIdForFill", "fill", "fillPaints", "fillPaints"),
            (
                "styleIdForStrokeFill",
                "stroke",
                "strokePaints",
                "fillPaints",
            ),
        ] {
            let Some(style) = node.get(reference).and_then(|id| scene.resolve(id)) else {
                continue;
            };
            if let Some(paints) = scene.nodes[style].get(theirs) {
                node.insert(own.into(), paints.clone());
                used.insert(slot.into(), style.into());
            }
        }
        if let Some(style) = node.get("styleIdForText").and_then(|id| scene.resolve(id)) {
            let look = &scene.nodes[style];
            if look.contains_key("fontName") {
                for field in TEXT_LOOK {
                    if *field == "styleIdForText" {
                        continue;
                    }
                    match look.get(*field) {
                        Some(value) => node.insert((*field).into(), value.clone()),
                        None => node.remove(*field),
                    };
                }
                used.insert("text".into(), style.into());
            }
        }
        for style in used.values().filter_map(Value::as_str) {
            self.styles.insert(style.to_owned());
        }
        used
    }

    fn layer(&mut self, id: &str, place: Place) -> Result<Value, ImportError> {
        self.count += 1;
        if self.count > MAX_IMPORT_NODES {
            return Err(ImportError::TooLarge("node count"));
        }
        if place.depth >= MAX_LAYER_DEPTH {
            return Err(ImportError::TooLarge("nesting"));
        }
        let mut node = self.effective(id);
        let modes = self.enter_modes(&node);
        let styles = self.apply_styles(&mut node);
        let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
        let set = |key: &str| node.get(key).and_then(Value::as_bool) == Some(true);
        let partial = kind == "ELLIPSE" && is_partial(node.get("arcData"));
        let own = Affine::read(node.get("transform").unwrap_or(&Value::Null));
        let absolute = place.absolute.after(own);
        let in_frame = place.group.after(own);
        // A slanted shape is kept as the outline it has: the layers here only
        // turn.
        let slanted = matches!(kind, "RECTANGLE" | "ROUNDED_RECTANGLE" | "ELLIPSE")
            && absolute.is_slanted()
            && !array(node.get("fillGeometry")).is_empty()
            && !array(node.get("fillPaints")).iter().any(|paint| {
                paint["type"].as_str() == Some("IMAGE") && paint["visible"].as_bool() != Some(false)
            });
        let kind = match kind {
            "SYMBOL" => "COMPONENT",
            "FRAME" if set("isStateGroup") => "COMPONENT_SET",
            "FRAME" if set("resizeToFit") => "GROUP",
            "ELLIPSE" if partial => "VECTOR",
            _ if slanted => "VECTOR",
            "ROUNDED_RECTANGLE" => "RECTANGLE",
            other => other,
        }
        .to_owned();

        let mut layer = Fields::new();
        let layer_id = if self.ids.is_empty() {
            id.to_owned()
        } else {
            format!("I{};{id}", self.ids.join(";"))
        };
        layer.insert("id".into(), layer_id.into());
        layer.insert("type".into(), kind.as_str().into());
        for key in ["name", "visible", "opacity", "locked"] {
            if let Some(value) = node.get(key) {
                layer.insert(key.into(), value.clone());
            }
        }
        if let Some((width, height)) = node.get("size").and_then(pair) {
            let corners = [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)]
                .map(|(x, y)| absolute.at(x, y));
            let side = |pick: fn((f64, f64)) -> f64| {
                let values = corners.map(pick);
                let low = values.into_iter().fold(f64::MAX, f64::min);
                (low, values.into_iter().fold(f64::MIN, f64::max) - low)
            };
            let ((x, box_width), (y, box_height)) = (side(|p| p.0), side(|p| p.1));
            layer.insert(
                "absoluteBoundingBox".into(),
                json!({"x": x, "y": y, "width": box_width, "height": box_height}),
            );
            layer.insert("size".into(), json!({"x": width, "y": height}));
        }
        layer.insert(
            "relativeTransform".into(),
            json!([
                [in_frame.a, in_frame.c, in_frame.e],
                [in_frame.b, in_frame.d, in_frame.f]
            ]),
        );
        let framed = matches!(
            kind.as_str(),
            "FRAME" | "COMPONENT" | "INSTANCE" | "COMPONENT_SET"
        );
        if framed {
            layer.insert("clipsContent".into(), (!set("frameMaskDisabled")).into());
        }
        if let Some(mode) = node.get("blendMode").and_then(Value::as_str)
            && !matches!(mode, "PASS_THROUGH" | "NORMAL")
        {
            layer.insert("blendMode".into(), mode.into());
        }
        if set("mask") {
            layer.insert("isMask".into(), true.into());
        }
        // Only to tell that they are lost.
        if (array(node.get("prototypeInteractions")).iter())
            .any(|interaction| interaction["isDeleted"].as_bool() != Some(true))
        {
            layer.insert("interactions".into(), json!([{}]));
        }
        let effects: Vec<Value> = array(node.get("effects"))
            .iter()
            .filter(|effect| effect["visible"].as_bool() != Some(false))
            .cloned()
            .collect();
        if !effects.is_empty() {
            layer.insert("effects".into(), effects.into());
        }
        if kind != "GROUP" {
            self.paint(&node, &mut layer);
        }
        shape(&node, &mut layer);
        if !matches!(
            kind.as_str(),
            "RECTANGLE" | "ELLIPSE" | "TEXT" | "GROUP" | "SECTION"
        ) && !framed
        {
            self.outline(&node, &mut layer);
        }
        if kind == "TEXT" {
            self.characters(&node, &mut layer);
        }
        if !styles.is_empty() {
            layer.insert("styles".into(), styles.into());
        }
        let layout = framed.then(|| auto_layout(&node, &mut layer)).flatten();
        placing(&node, place.layout, &mut layer);

        let inside = Place {
            absolute,
            group: if kind == "GROUP" {
                in_frame
            } else {
                Affine::NONE
            },
            layout,
            depth: place.depth + 1,
        };
        let children = if kind == "INSTANCE" {
            let symbol = symbol_of(&node).unwrap_or_default().to_owned();
            if !symbol.is_empty() {
                layer.insert("componentId".into(), symbol.as_str().into());
            }
            self.enter(id, &node);
            let children = self.layers(&symbol, inside);
            self.levels.pop();
            self.ids.pop();
            self.keys.pop();
            children?
        } else if set("sectionContentsHidden") {
            Vec::new()
        } else {
            self.layers(id, inside)?
        };
        self.modes.truncate(modes);
        if !children.is_empty() {
            layer.insert("children".into(), children.into());
        }
        Ok(Value::Object(layer))
    }

    /// Start building the layers of an instance.
    fn enter(&mut self, id: &str, node: &Fields) {
        let mut overrides: HashMap<String, Vec<Fields>> = HashMap::new();
        for change in items(node, "symbolData", "symbolOverrides") {
            if let (Some(path), Some(fields)) = (change["guidPath"].as_str(), change.as_object()) {
                overrides
                    .entry(path.to_owned())
                    .or_default()
                    .push(fields.clone());
            }
        }
        let derived = array(node.get("derivedSymbolData"))
            .iter()
            .filter_map(|computed| {
                let path = computed["guidPath"].as_str()?;
                Some((path.to_owned(), computed.as_object()?.clone()))
            })
            .collect();
        let mut properties = HashMap::new();
        for assigned in array(node.get("componentPropAssignments")) {
            let Some(property) = assigned["defID"].as_str() else {
                continue;
            };
            // It may in turn be a property of the instance around this one.
            let outer = assigned["varValue"]["value"]["propRefValue"]["defId"]
                .as_str()
                .and_then(|id| {
                    self.levels
                        .last()?
                        .properties
                        .get(self.scene.property_root(id))
                });
            let value = outer.cloned().unwrap_or_else(|| {
                let plain = &assigned["value"];
                if plain.as_object().is_some_and(|value| !value.is_empty()) {
                    plain.clone()
                } else {
                    assigned["varValue"]["value"].clone()
                }
            });
            properties.insert(self.scene.property_root(property).to_owned(), value);
        }
        let key = node.get("overrideKey").and_then(Value::as_str);
        self.keys.push(key.unwrap_or(id).to_owned());
        self.ids.push(id.to_owned());
        self.levels.push(Level {
            start: self.ids.len(),
            overrides,
            derived,
            properties,
        });
    }

    /// Fills and strokes, with the colors of their variables.
    fn paint(&self, node: &Fields, layer: &mut Fields) {
        for (from, to) in [("fillPaints", "fills"), ("strokePaints", "strokes")] {
            let paints: Vec<Value> = array(node.get(from))
                .iter()
                .map(|paint| self.one_paint(paint))
                .collect();
            if !paints.is_empty() {
                layer.insert(to.into(), paints.into());
            }
        }
        let stroked = array(node.get("strokePaints"))
            .iter()
            .any(|paint| paint["visible"].as_bool() != Some(false));
        if !stroked {
            return;
        }
        for key in ["strokeWeight", "strokeAlign"] {
            if let Some(value) = node.get(key) {
                layer.insert(key.into(), value.clone());
            }
        }
        if let Some(dashes) = node.get("dashPattern") {
            layer.insert("strokeDashes".into(), dashes.clone());
        }
        if node
            .get("borderStrokeWeightsIndependent")
            .and_then(Value::as_bool)
            == Some(true)
        {
            let side = |key: &str| node.get(key).and_then(Value::as_f64).unwrap_or(0.0);
            layer.insert(
                "individualStrokeWeights".into(),
                json!({
                    "top": side("borderTopWeight"),
                    "right": side("borderRightWeight"),
                    "bottom": side("borderBottomWeight"),
                    "left": side("borderLeftWeight"),
                }),
            );
        }
    }

    fn one_paint(&self, paint: &Value) -> Value {
        let mut result = Fields::new();
        for key in ["type", "opacity", "visible"] {
            if let Some(value) = paint.get(key) {
                result.insert(key.into(), value.clone());
            }
        }
        let kind = paint["type"].as_str().unwrap_or_default();
        if kind == "SOLID" {
            let color = self
                .variable_color(&paint["colorVar"])
                .unwrap_or_else(|| paint["color"].clone());
            result.insert("color".into(), color);
        } else if kind == "IMAGE" {
            result.insert("imageRef".into(), paint["image"]["hash"].clone());
            let mode = paint["imageScaleMode"].as_str().unwrap_or("STRETCH");
            result.insert("scaleMode".into(), mode.into());
            let cropped = mode == "STRETCH" && {
                let turn = Affine::read(&paint["transform"]);
                let off = [turn.a - 1.0, turn.b, turn.c, turn.d - 1.0, turn.e, turn.f];
                off.iter().any(|value| value.abs() > 1e-3)
            };
            if cropped {
                result.insert("imageTransform".into(), json!([]));
            }
            let adjusted = paint["paintFilter"].as_object().is_some_and(|filter| {
                filter
                    .values()
                    .any(|value| value.as_f64().is_some_and(|value| value != 0.0))
            });
            if adjusted {
                result.insert("filters".into(), json!({}));
            }
        } else if kind.starts_with("GRADIENT_") {
            let varied = array(paint.get("stopsVar"));
            let stops: Vec<Value> = if varied.is_empty() {
                array(paint.get("stops")).to_vec()
            } else {
                varied
                    .iter()
                    .map(|stop| {
                        let color = self
                            .variable_color(&stop["colorVar"])
                            .unwrap_or_else(|| stop["color"].clone());
                        json!({"position": stop["position"], "color": color})
                    })
                    .collect()
            };
            result.insert("gradientStops".into(), stops.into());
            let turn = Affine::read(&paint["transform"]);
            result.insert(
                "gradientTransform".into(),
                json!([[turn.a, turn.c, turn.e], [turn.b, turn.d, turn.f]]),
            );
        }
        Value::Object(result)
    }

    /// The color of the variable that `data` names: the one saved beside it
    /// may be old.
    fn variable_color(&self, data: &Value) -> Option<Value> {
        let mut alias = &data["value"]["alias"];
        for _ in 0..8 {
            let variable = &self.scene.nodes[self.scene.resolve(alias)?];
            let set = variable
                .get("variableSetID")
                .and_then(|set| self.scene.resolve(set));
            let mode = set.and_then(|set| {
                self.modes
                    .iter()
                    .rfind(|(chosen, _)| chosen == set)
                    .map(|(_, mode)| mode)
                    .or_else(|| self.scene.modes.get(set))
            });
            let values = items(variable, "variableDataValues", "entries");
            let entry = values
                .iter()
                .find(|entry| mode.is_some_and(|mode| entry["modeID"].as_str() == Some(mode)))
                .or_else(|| values.first())?;
            let value = &entry["variableData"]["value"];
            if value["colorValue"].is_object() {
                return Some(value["colorValue"].clone());
            }
            alias = &value["alias"];
        }
        None
    }

    /// The drawing of a vector, line, star or combined shape.
    fn outline(&self, node: &Fields, layer: &mut Fields) {
        let visible = |key: &str| {
            array(node.get(key))
                .iter()
                .any(|paint| paint["visible"].as_bool() != Some(false))
        };
        let blob = |index: &Value| {
            let index = usize::try_from(index.as_u64()?).ok()?;
            unhex(self.scene.blobs.get(index)?["bytes"].as_str()?)
        };
        let geometry = |key: &str| -> Vec<Value> {
            array(node.get(key))
                .iter()
                .filter_map(|path| {
                    let rule = match path["windingRule"].as_str() {
                        Some("ODD") => "EVENODD",
                        _ => "NONZERO",
                    };
                    let data = commands(&blob(&path["commandsBlob"])?)?;
                    (!data.is_empty()).then(|| json!({"windingRule": rule, "path": data}))
                })
                .collect()
        };
        let area = geometry("fillGeometry");
        // The line itself rather than the area it covers, so that it stays a
        // stroke that can be edited.
        if visible("strokePaints") && !(visible("fillPaints") && !area.is_empty()) {
            let line = node
                .get("vectorData")
                .and_then(|vector| {
                    let size = pair(node.get("size")?)?;
                    let drawn = pair(&vector["normalizedSize"]).unwrap_or(size);
                    let scale =
                        |size: f64, drawn: f64| if drawn > 0.0 { size / drawn } else { 1.0 };
                    let network = blob(&vector["vectorNetworkBlob"])?;
                    lines(&network, (scale(size.0, drawn.0), scale(size.1, drawn.1)))
                })
                .filter(|data| !data.is_empty());
            if let Some(data) = line {
                layer.insert(
                    "vectorPaths".into(),
                    json!([{"windingRule": "NONE", "data": data}]),
                );
                return;
            }
        }
        layer.insert("fillGeometry".into(), area.into());
        layer.insert("strokeGeometry".into(), geometry("strokeGeometry").into());
    }

    fn characters(&self, node: &Fields, layer: &mut Fields) {
        let text = node.get("textData").unwrap_or(&Value::Null);
        let characters = text["characters"].as_str().unwrap_or_default();
        layer.insert("characters".into(), characters.into());
        // A text may have all its letters styled apart from the layer.
        let mut node = node.clone();
        let own = array(text.get("characterStyleIDs"));
        let table = array(text.get("styleOverrideTable"));
        if !table.is_empty() && !own.is_empty() {
            let mut counts: HashMap<u64, usize> = HashMap::new();
            for id in own {
                *counts.entry(id.as_u64().unwrap_or(0)).or_default() += 1;
            }
            let length = characters.encode_utf16().count();
            *counts.entry(0).or_default() += length.saturating_sub(own.len());
            counts.retain(|_, count| *count > 0);
            if counts.len() > 1 {
                layer.insert("characterStyleOverrides".into(), own.into());
            }
            let main = counts
                .iter()
                .max_by_key(|(id, count)| (**count, std::cmp::Reverse(**id)))
                .map_or(0, |(id, _)| *id);
            let change = table
                .iter()
                .find(|change| main != 0 && change["styleID"].as_u64() == Some(main))
                .and_then(Value::as_object);
            if let Some(change) = change {
                overlay(&mut node, change);
                if change.contains_key("fillPaints") {
                    self.paint(&node, layer);
                }
            }
        }
        let field = |key: &str| node.get(key).unwrap_or(&Value::Null);
        let size = field("fontSize").as_f64().unwrap_or(12.0);
        let font = field("fontName");
        let (family, face) = (
            font["family"].as_str().unwrap_or_default(),
            font["style"].as_str().unwrap_or_default(),
        );
        let weight = self
            .scene
            .weights
            .get(&(family.to_owned(), face.to_owned()))
            .copied()
            .filter(|weight| *weight > 0.0)
            .unwrap_or_else(|| weight_of(face));
        let lower = face.to_lowercase();
        let mut style = Fields::new();
        style.insert("fontFamily".into(), family.into());
        style.insert("fontWeight".into(), weight.into());
        style.insert("fontSize".into(), size.into());
        style.insert(
            "italic".into(),
            (lower.contains("italic") || lower.contains("oblique")).into(),
        );
        let measured = |key: &str| {
            let value = field(key);
            Some((value["value"].as_f64()?, value["units"].as_str()?))
        };
        if let Some((value, units)) = measured("letterSpacing") {
            let spacing = match units {
                "PERCENT" => value / 100.0 * size,
                "RAW" => value * size,
                _ => value,
            };
            style.insert("letterSpacing".into(), spacing.into());
        }
        match measured("lineHeight") {
            Some((value, "PIXELS")) => {
                style.insert("lineHeightUnit".into(), "PIXELS".into());
                style.insert("lineHeightPx".into(), value.into());
            }
            Some((value, "RAW")) => {
                style.insert("lineHeightUnit".into(), "FONT_SIZE_%".into());
                style.insert("lineHeightPercentFontSize".into(), (value * 100.0).into());
            }
            // Percentages are of the font's own height: 100 is automatic.
            _ => {
                style.insert("lineHeightUnit".into(), "AUTO".into());
            }
        }
        for key in [
            "textAlignHorizontal",
            "textAutoResize",
            "textCase",
            "textDecoration",
        ] {
            if let Some(value) = node.get(key) {
                style.insert(key.into(), value.clone());
            }
        }
        layer.insert("style".into(), style.into());
    }
}

/// The main component an instance shows.
fn symbol_of(node: &Fields) -> Option<&str> {
    node.get("overriddenSymbolID")
        .and_then(Value::as_str)
        .or_else(|| node.get("symbolData")?["symbolID"].as_str())
}

/// Put the fields of `change` over those of a layer. A value set by hand
/// also takes away the style that would set it.
fn overlay(node: &mut Fields, change: &Fields) {
    let set = |key: &str| change.contains_key(key);
    if set("fillPaints") {
        node.remove("styleIdForFill");
    }
    if set("strokePaints") {
        node.remove("styleIdForStrokeFill");
    }
    if TEXT_LOOK.iter().any(|key| set(key)) {
        node.remove("styleIdForText");
    }
    if set("cornerRadius") {
        for corner in CORNERS {
            node.remove(corner);
        }
    }
    for (key, value) in change {
        match key.as_str() {
            "guid" | "guidPath" | "parentIndex" | "type" | "phase" | "styleID" | "key"
            | "overrideKey" | "overriddenSymbolID" | "derivedTextData" | "derivedSymbolData" => {}
            // Each instance around adds its own.
            "componentPropAssignments" => {
                let mut all = array(node.get(key)).to_vec();
                all.extend(array(Some(value)).iter().cloned());
                node.insert(key.clone(), all.into());
            }
            "symbolData" => {}
            _ => {
                node.insert(key.clone(), value.clone());
            }
        }
    }
}

/// Corners and constraints.
fn shape(node: &Fields, layer: &mut Fields) {
    if let Some(radius) = node.get("cornerRadius") {
        layer.insert("cornerRadius".into(), radius.clone());
    }
    let corners = CORNERS.map(|corner| node.get(corner).and_then(Value::as_f64));
    if corners.iter().any(Option::is_some) {
        let corners = corners.map(|corner| corner.unwrap_or(0.0));
        layer.insert("cornerRadius".into(), corners[0].into());
        layer.insert("rectangleCornerRadii".into(), json!(corners));
    }
    let constraint = |key: &str, names: [&str; 3]| match node.get(key).and_then(Value::as_str) {
        Some("MAX" | "FIXED_MAX") => names[1].to_owned(),
        Some("STRETCH") => names[2].to_owned(),
        Some(other @ ("CENTER" | "SCALE")) => other.to_owned(),
        _ => names[0].to_owned(),
    };
    layer.insert(
        "constraints".into(),
        json!({
            "horizontal": constraint("horizontalConstraint", ["LEFT", "RIGHT", "LEFT_RIGHT"]),
            "vertical": constraint("verticalConstraint", ["TOP", "BOTTOM", "TOP_BOTTOM"]),
        }),
    );
}

/// The auto layout of a frame, and whether it goes sideways.
fn auto_layout(node: &Fields, layer: &mut Fields) -> Option<bool> {
    let text = |key: &str| node.get(key).and_then(Value::as_str);
    let mode = text("stackMode").filter(|mode| *mode != "NONE")?;
    layer.insert("layoutMode".into(), mode.into());
    let sideways = match mode {
        "HORIZONTAL" => true,
        "VERTICAL" => false,
        _ => return None,
    };
    let length = |key: &str| node.get(key).and_then(Value::as_f64);
    let all = length("stackPadding").unwrap_or(0.0);
    for (to, from, plain) in [
        ("itemSpacing", "stackSpacing", 0.0),
        ("paddingLeft", "stackHorizontalPadding", all),
        ("paddingTop", "stackVerticalPadding", all),
        ("paddingRight", "stackPaddingRight", all),
        ("paddingBottom", "stackPaddingBottom", all),
    ] {
        layer.insert(to.into(), length(from).unwrap_or(plain).into());
    }
    let main = match text("stackPrimaryAlignItems") {
        Some("CENTER") => "CENTER",
        Some("MAX") => "MAX",
        Some("SPACE_EVENLY" | "SPACE_BETWEEN") => "SPACE_BETWEEN",
        _ => "MIN",
    };
    layer.insert("primaryAxisAlignItems".into(), main.into());
    let cross = text("stackCounterAlignItems").unwrap_or("MIN");
    layer.insert("counterAxisAlignItems".into(), cross.into());
    // Fitting the content is the rule along the layout, not across it.
    let hug = |key: &str, plain: bool| text(key).map_or(plain, |sizing| sizing != "FIXED");
    let size = |hug: bool| if hug { "HUG" } else { "FIXED" };
    let main = size(hug("stackPrimarySizing", true));
    let cross = size(hug("stackCounterSizing", false));
    let (width, height) = if sideways {
        (main, cross)
    } else {
        (cross, main)
    };
    layer.insert("layoutSizingHorizontal".into(), width.into());
    layer.insert("layoutSizingVertical".into(), height.into());
    if text("stackWrap") == Some("WRAP") {
        layer.insert("layoutWrap".into(), "WRAP".into());
    }
    Some(sideways)
}

/// How the auto layout around a layer places it.
fn placing(node: &Fields, layout: Option<bool>, layer: &mut Fields) {
    let Some(sideways) = layout else { return };
    if node.get("stackPositioning").and_then(Value::as_str) == Some("ABSOLUTE") {
        layer.insert("layoutPositioning".into(), "ABSOLUTE".into());
        return;
    }
    let (main, cross) = if sideways {
        ("layoutSizingHorizontal", "layoutSizingVertical")
    } else {
        ("layoutSizingVertical", "layoutSizingHorizontal")
    };
    let grows = node.get("stackChildPrimaryGrow").and_then(Value::as_f64);
    if grows.is_some_and(|grow| grow > 0.0) {
        layer.insert(main.into(), "FILL".into());
    }
    if node.get("stackChildAlignSelf").and_then(Value::as_str) == Some("STRETCH") {
        layer.insert(cross.into(), "FILL".into());
    }
}

/// Whether an ellipse is only an arc, a slice or a ring.
fn is_partial(arc: Option<&Value>) -> bool {
    let Some(arc) = arc else { return false };
    let part = |key: &str| arc[key].as_f64().unwrap_or(0.0);
    let sweep = (part("endingAngle") - part("startingAngle")).abs();
    part("innerRadius") > 0.0 || (sweep > 0.0 && sweep < std::f64::consts::TAU - 1e-3)
}

/// Weight of a font style from its name, such as `96pt ExtraBold Italic`.
fn weight_of(face: &str) -> f64 {
    let name: String = face
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .collect();
    const NAMES: [(&str, f64); 13] = [
        ("extralight", 200.0),
        ("ultralight", 200.0),
        ("semibold", 600.0),
        ("demibold", 600.0),
        ("extrabold", 800.0),
        ("ultrabold", 800.0),
        ("hairline", 100.0),
        ("thin", 100.0),
        ("light", 300.0),
        ("medium", 500.0),
        ("black", 900.0),
        ("heavy", 900.0),
        ("bold", 700.0),
    ];
    NAMES
        .iter()
        .find(|(part, _)| name.contains(part))
        .map_or(400.0, |(_, weight)| *weight)
}

fn array(value: Option<&Value>) -> &[Value] {
    value
        .and_then(Value::as_array)
        .map_or(&[], |list| list.as_slice())
}

fn items<'a>(node: &'a Fields, key: &str, list: &str) -> &'a [Value] {
    array(node.get(key).and_then(|value| value.get(list)))
}

fn pair(value: &Value) -> Option<(f64, f64)> {
    Some((value["x"].as_f64()?, value["y"].as_f64()?))
}

/// Little-endian numbers of a blob.
struct Numbers<'a>(&'a [u8]);

impl Numbers<'_> {
    fn four(&mut self) -> Option<[u8; 4]> {
        let (bytes, rest) = self.0.split_first_chunk::<4>()?;
        self.0 = rest;
        Some(*bytes)
    }

    fn whole(&mut self) -> Option<usize> {
        usize::try_from(u32::from_le_bytes(self.four()?)).ok()
    }

    fn point(&mut self) -> Option<(f64, f64)> {
        let x = f32::from_le_bytes(self.four()?);
        let y = f32::from_le_bytes(self.four()?);
        (x.is_finite() && y.is_finite()).then_some((x.into(), y.into()))
    }
}

/// The commands of an outline as SVG path data.
fn commands(blob: &[u8]) -> Option<String> {
    let mut numbers = Numbers(blob);
    let mut data = String::new();
    while let Some((command, rest)) = numbers.0.split_first() {
        numbers.0 = rest;
        let (letter, points) = match command {
            0 => ('Z', 0),
            1 => ('M', 1),
            2 => ('L', 1),
            3 => ('Q', 2),
            4 => ('C', 3),
            _ => return None,
        };
        data.push(letter);
        for _ in 0..points {
            let (x, y) = numbers.point()?;
            write!(data, " {x} {y}").ok()?;
        }
        data.push(' ');
    }
    Some(data)
}

/// The lines of a vector network as SVG path data. Where more than two lines
/// meet, each one starts a path of its own.
fn lines(blob: &[u8], (sx, sy): (f64, f64)) -> Option<String> {
    type Point = (f64, f64);
    let mut numbers = Numbers(blob);
    let (vertex_count, segment_count) = (numbers.whole()?, numbers.whole()?);
    numbers.whole()?;
    if vertex_count > blob.len() / 12 || segment_count > blob.len() / 28 {
        return None;
    }
    let scale = |(x, y): Point| (x * sx, y * sy);
    let mut vertices = Vec::with_capacity(vertex_count);
    for _ in 0..vertex_count {
        numbers.whole()?;
        vertices.push(scale(numbers.point()?));
    }
    // Both ends of each line, with the handle that leaves it.
    let mut segments: Vec<[(usize, Point); 2]> = Vec::with_capacity(segment_count);
    let mut touching: Vec<Vec<usize>> = vec![Vec::new(); vertex_count];
    for index in 0..segment_count {
        numbers.whole()?;
        let mut end = || -> Option<(usize, Point)> {
            let vertex = numbers.whole().filter(|vertex| *vertex < vertex_count)?;
            Some((vertex, scale(numbers.point()?)))
        };
        let ends = [end()?, end()?];
        touching[ends[0].0].push(index);
        touching[ends[1].0].push(index);
        segments.push(ends);
    }
    let mut used = vec![false; segment_count];
    let mut data = String::new();
    // First from the loose ends and the crossings, then what is left: rings.
    let ends = (0..vertex_count).filter(|vertex| touching[*vertex].len() != 2);
    for start in ends.chain(0..vertex_count) {
        for first in &touching[start] {
            if used[*first] {
                continue;
            }
            let (x, y) = vertices[start];
            write!(data, "M {x} {y} ").ok()?;
            let (mut at, mut next) = (start, Some(*first));
            while let Some(index) = next {
                used[index] = true;
                let [a, b] = segments[index];
                let (from, to) = if a.0 == at { (a, b) } else { (b, a) };
                let (p, q) = (vertices[from.0], vertices[to.0]);
                if from.1 == (0.0, 0.0) && to.1 == (0.0, 0.0) {
                    write!(data, "L {} {} ", q.0, q.1).ok()?;
                } else {
                    let (h, k) = (
                        (p.0 + from.1.0, p.1 + from.1.1),
                        (q.0 + to.1.0, q.1 + to.1.1),
                    );
                    write!(data, "C {} {} {} {} {} {} ", h.0, h.1, k.0, k.1, q.0, q.1).ok()?;
                }
                at = to.0;
                next = (at != start && touching[at].len() == 2)
                    .then(|| touching[at].iter().copied().find(|index| !used[*index]))
                    .flatten();
            }
            if at == start {
                data.push_str("Z ");
            }
        }
    }
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        figma_kiwi::tests::schema,
        import::{ImportResult, import_figma_file},
    };
    use designer_core::{ComponentRole, Node, NodeId, NodeKind, Overridable};
    use std::{io::Write as _, path::PathBuf};

    /// The part of Figma's schema that the tests use.
    const TYPES: &str = "
        GUID struct a:uint b:uint
        GUIDPath message guids:GUID[]
        Vector struct x:float y:float
        Matrix struct m00:float m01:float m02:float m10:float m11:float m12:float
        Color struct r:float g:float b:float a:float
        ParentIndex struct guid:GUID position:string
        NodeType enum NONE DOCUMENT CANVAS FRAME VECTOR ROUNDED_RECTANGLE TEXT SYMBOL INSTANCE VARIABLE
        PaintType enum SOLID IMAGE
        ScaleMode enum STRETCH FIT FILL
        Units enum RAW PIXELS PERCENT
        PropField enum VISIBLE TEXT_DATA
        StackMode enum NONE HORIZONTAL VERTICAL
        Reference message guid:GUID
        VariableValue message alias:Reference colorValue:Color
        VariableData message value:VariableValue
        VariableEntry message modeID:GUID variableData:VariableData
        VariableValues message entries:VariableEntry[]
        Image message hash:byte[]
        Paint message type:PaintType color:Color opacity:float visible:bool colorVar:VariableData image:Image imageScaleMode:ScaleMode
        Number struct value:float units:Units
        FontName struct family:string style:string postscript:string
        TextData message characters:string
        VectorData message vectorNetworkBlob:uint normalizedSize:Vector
        PropValue message boolValue:bool textValue:TextData
        PropAssignment message defID:GUID value:PropValue
        PropRef message defID:GUID componentPropNodeField:PropField
        SymbolData message symbolID:GUID symbolOverrides:NodeChange[]
        NodeChange message guid:GUID parentIndex:ParentIndex type:NodeType name:string visible:bool internalOnly:bool resizeToFit:bool size:Vector transform:Matrix fillPaints:Paint[] strokePaints:Paint[] strokeWeight:float styleIdForText:Reference fontName:FontName fontSize:float lineHeight:Number letterSpacing:Number textData:TextData vectorData:VectorData symbolData:SymbolData derivedSymbolData:NodeChange[] guidPath:GUIDPath componentPropRefs:PropRef[] componentPropAssignments:PropAssignment[] variableDataValues:VariableValues stackMode:StackMode stackSpacing:float
        Blob struct bytes:byte[]
        Message message nodeChanges:NodeChange[] blobs:Blob[]
        ";

    fn message(nodes: Value, blobs: Value) -> Vec<u8> {
        let types = schema(TYPES);
        let message = Schema::read(&types, |_, _| true)
            .unwrap()
            .encode("Message", &json!({"nodeChanges": nodes, "blobs": blobs}));
        let deflate = |data: &[u8]| {
            let mut writer = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
            writer.write_all(data).unwrap();
            writer.finish().unwrap()
        };
        let packed = ruzstd::encoding::compress_to_vec(
            &message[..],
            ruzstd::encoding::CompressionLevel::Fastest,
        );
        let mut file = b"fig-kiwi\x6e\0\0\0".to_vec();
        for part in [deflate(&types), packed] {
            file.extend((part.len() as u32).to_le_bytes());
            file.extend(part);
        }
        file
    }

    /// A node of the list, with its place among its siblings.
    fn node(id: &str, parent: &str, kind: &str, rest: Value) -> Value {
        let mut node = json!({
            "guid": id, "type": kind, "name": format!("{kind} {id}"),
            "parentIndex": {"guid": parent, "position": id},
        });
        for (key, value) in rest.as_object().unwrap() {
            node[key] = value.clone();
        }
        node
    }

    fn at(x: f64, y: f64) -> Value {
        json!({"m00": 1, "m01": 0, "m02": x, "m10": 0, "m11": 1, "m12": y})
    }

    fn solid(r: f64, g: f64, b: f64) -> Value {
        json!([{"type": "SOLID", "color": {"r": r, "g": g, "b": b, "a": 1}}])
    }

    fn pages(rest: Vec<Value>) -> Value {
        let mut nodes = vec![
            json!({"guid": "0:0", "type": "DOCUMENT", "name": "Document"}),
            node("0:1", "0:0", "CANVAS", json!({"name": "Inicio"})),
            node("0:2", "0:0", "CANVAS", json!({"internalOnly": true})),
        ];
        nodes.extend(rest);
        nodes.into()
    }

    struct TempFile(PathBuf);

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn import(name: &str, bytes: &[u8]) -> Result<ImportResult, ImportError> {
        let file = std::env::temp_dir().join(format!("designer-{}-{name}.fig", std::process::id()));
        let file = TempFile(file);
        std::fs::write(&file.0, bytes).unwrap();
        import_figma_file(&file.0)
    }

    fn found<'a>(result: &'a ImportResult, source: &str) -> &'a Node {
        let id: NodeId = result
            .report
            .id_map
            .iter()
            .find(|mapping| mapping.source_id == source)
            .unwrap_or_else(|| panic!("no {source}"))
            .node;
        result
            .document
            .pages
            .iter()
            .find_map(|page| page.node(id))
            .unwrap()
    }

    #[test]
    fn layers_keep_their_place_order_style_and_variables() {
        let nodes = pages(vec![
            node(
                "1:3",
                "0:2",
                "VARIABLE",
                json!({"variableDataValues": {"entries": [{"modeID": "1:0", "variableData":
                    {"value": {"colorValue": {"r": 0, "g": 0, "b": 1, "a": 1}}}}]}}),
            ),
            node(
                "1:4",
                "0:2",
                "TEXT",
                json!({"name": "Título", "fontSize": 40,
                    "fontName": {"family": "Onest", "style": "SemiBold Italic", "postscript": ""},
                    "lineHeight": {"value": 1.5, "units": "RAW"},
                    "letterSpacing": {"value": -5, "units": "PERCENT"}}),
            ),
            node(
                "2:1",
                "0:1",
                "FRAME",
                json!({"size": {"x": 300, "y": 200}, "transform": at(10.0, 20.0)}),
            ),
            // Its color is saved black: the variable has the real one.
            node(
                "2:3",
                "2:2",
                "ROUNDED_RECTANGLE",
                json!({"size": {"x": 30, "y": 40}, "transform": at(5.0, 6.0), "fillPaints": [
                    {"type": "SOLID", "color": {"r": 0, "g": 0, "b": 0, "a": 1},
                     "colorVar": {"value": {"alias": {"guid": "1:3"}}}}]}),
            ),
            node(
                "2:2",
                "2:1",
                "FRAME",
                json!({"resizeToFit": true, "size": {"x": 30, "y": 40}, "transform": at(50.0, 60.0)}),
            ),
            node(
                "2:4",
                "2:1",
                "TEXT",
                json!({"size": {"x": 80, "y": 60}, "transform": at(0.0, 0.0), "fontSize": 12,
                    "textData": {"characters": "Hola"}, "styleIdForText": {"guid": "1:4"}}),
            ),
        ]);
        let result = import("layers", &message(nodes, json!([]))).unwrap();
        assert_eq!(result.document.pages.len(), 1);
        assert_eq!(result.document.pages[0].name, "Inicio");
        assert!(result.report.warnings.is_empty(), "{:?}", result.report);
        let rectangle = found(&result, "2:3");
        assert_eq!(rectangle.fill, Some(designer_core::Color::rgb(0, 0, 255)));
        let frame = found(&result, "2:1");
        assert_eq!((frame.bounds.x, frame.bounds.y), (10.0, 20.0));
        let group = found(&result, "2:2");
        assert!(matches!(group.kind, NodeKind::Group));
        let (x, y) = (
            group.bounds.x + rectangle.bounds.x,
            group.bounds.y + rectangle.bounds.y,
        );
        assert_eq!((x, y), (55.0, 66.0));
        let NodeKind::Text { content, style } = &found(&result, "2:4").kind else {
            panic!("a text");
        };
        assert_eq!(content, "Hola");
        assert_eq!(
            (style.family.as_str(), style.weight, style.size),
            ("Onest", 600, 40.0)
        );
        assert!(style.italic);
        assert_eq!(style.letter_spacing, -2.0);
        assert_eq!(style.line_height, designer_core::LineHeight::Percent(150.0));
        assert_eq!(result.document.styles.texts.len(), 1);
    }

    #[test]
    fn instances_are_built_from_their_component() {
        let size = json!({"x": 100, "y": 20});
        let label = |id: &str, parent: &str, text: &str, property: &str| {
            node(
                id,
                parent,
                "TEXT",
                json!({"size": size, "textData": {"characters": text}, "componentPropRefs":
                    [{"defID": property, "componentPropNodeField": "TEXT_DATA"}]}),
            )
        };
        let nodes = pages(vec![
            node("3:1", "0:1", "SYMBOL", json!({"size": size})),
            label("3:2", "3:1", "Botón", "9:1"),
            node(
                "3:3",
                "3:1",
                "ROUNDED_RECTANGLE",
                json!({"size": size, "fillPaints": solid(1.0, 0.0, 0.0)}),
            ),
            // A card that has a button inside.
            node("4:1", "0:1", "SYMBOL", json!({"size": {"x": 200, "y": 90}})),
            node(
                "4:2",
                "4:1",
                "INSTANCE",
                json!({"size": size, "transform": at(7.0, 8.0),
                "symbolData": {"symbolID": "3:1"}, "componentPropAssignments":
                [{"defID": "9:1", "value": {"textValue": {"characters": "Comprar"}}}]}),
            ),
            node(
                "5:1",
                "0:1",
                "INSTANCE",
                json!({"size": {"x": 200, "y": 90}, "transform": at(500.0, 0.0),
                "symbolData": {"symbolID": "4:1", "symbolOverrides": [
                    {"guidPath": "4:2;3:3", "fillPaints": solid(0.0, 1.0, 0.0)},
                    {"guidPath": "4:2", "visible": false}]},
                "derivedSymbolData": [{"guidPath": "4:2;3:2", "size": {"x": 60, "y": 20}}]}),
            ),
        ]);
        let result = import("instances", &message(nodes, json!([]))).unwrap();
        let inner = found(&result, "I5:1;4:2");
        assert!(!inner.visible);
        assert_eq!((inner.bounds.x, inner.bounds.y), (7.0, 8.0));
        let text = found(&result, "I5:1;4:2;3:2");
        assert!(matches!(&text.kind, NodeKind::Text { content, .. } if content == "Comprar"));
        assert_eq!(text.bounds.width, 60.0);
        let rectangle = found(&result, "I5:1;4:2;3:3");
        assert_eq!(rectangle.fill, Some(designer_core::Color::rgb(0, 255, 0)));
        assert!(matches!(&found(&result, "I4:2;3:2").kind,
            NodeKind::Text { content, .. } if content == "Comprar"));
        // It is linked: only what it changes is its own.
        let Some(ComponentRole::Copy { source, overridden }) = &rectangle.component else {
            panic!("a copy: {:?}", rectangle.component);
        };
        assert_eq!(*source, found(&result, "I4:2;3:3").id);
        assert_eq!(overridden.iter().collect::<Vec<_>>(), [&Overridable::Fill]);
        let instance = found(&result, "5:1");
        assert!(matches!(
            instance.component,
            Some(ComponentRole::Instance { .. })
        ));
    }

    #[test]
    fn a_component_inside_itself_is_rejected() {
        let nodes = pages(vec![
            node("3:1", "0:1", "SYMBOL", json!({})),
            node(
                "3:2",
                "3:1",
                "INSTANCE",
                json!({"symbolData": {"symbolID": "3:1"}}),
            ),
        ]);
        let error = import("cycle", &message(nodes, json!([]))).unwrap_err();
        assert!(matches!(error, ImportError::TooLarge("nesting")), "{error}");
    }

    #[test]
    fn a_stroked_vector_stays_a_line() {
        // Two lines that share a vertex, the second one curved.
        let mut network = Vec::new();
        for number in [3u32, 2, 0] {
            network.extend(number.to_le_bytes());
        }
        for (x, y) in [(0f32, 0f32), (10.0, 0.0), (10.0, 10.0)] {
            network.extend(0u32.to_le_bytes());
            network.extend(x.to_le_bytes());
            network.extend(y.to_le_bytes());
        }
        for (from, to, handle) in [(0u32, 1u32, 0f32), (1, 2, 4.0)] {
            network.extend(0u32.to_le_bytes());
            network.extend(from.to_le_bytes());
            network.extend(handle.to_le_bytes());
            network.extend(0f32.to_le_bytes());
            network.extend(to.to_le_bytes());
            network.extend([0; 8]);
        }
        assert_eq!(
            lines(&network, (2.0, 1.0)).unwrap(),
            "M 0 0 L 20 0 C 28 0 20 10 20 10 "
        );
        // An index out of the list, and a cut blob.
        assert!(lines(&network[..40], (1.0, 1.0)).is_none());
        let mut wrong = network.clone();
        wrong[12 + 36 + 4] = 9;
        assert!(lines(&wrong, (1.0, 1.0)).is_none());

        let hex: String = network.iter().map(|byte| format!("{byte:02x}")).collect();
        let vector = node(
            "2:1",
            "0:1",
            "VECTOR",
            json!({"size": {"x": 20, "y": 10}, "strokeWeight": 3, "strokePaints": solid(1.0, 0.0, 0.0),
                "vectorData": {"vectorNetworkBlob": 0, "normalizedSize": {"x": 10, "y": 10}}}),
        );
        let bytes = message(pages(vec![vector]), json!([{"bytes": hex}]));
        let result = import("vector", &bytes).unwrap();
        let vector = found(&result, "2:1");
        assert!(
            matches!(&vector.kind, NodeKind::Path { path } if path.segments.len() == 2 && !path.closed)
        );
        assert_eq!(vector.stroke.map(|stroke| stroke.width), Some(3.0));
        assert_eq!(vector.fill, None);
    }

    #[test]
    fn outlines_become_path_data() {
        let mut blob = vec![1];
        blob.extend([1f32, 2.0].map(f32::to_le_bytes).concat());
        blob.push(3);
        blob.extend([1f32, 2.0, 3.0, 4.5].map(f32::to_le_bytes).concat());
        blob.push(0);
        assert_eq!(commands(&blob).unwrap(), "M 1 2 Q 1 2 3 4.5 Z ");
        assert!(commands(&blob[..7]).is_none());
        assert!(commands(&[7]).is_none());
    }

    #[test]
    fn a_packed_file_brings_its_pictures_and_name() {
        let mut picture = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(4, 2)
            .write_to(&mut picture, image::ImageFormat::Png)
            .unwrap();
        let image = |id: &str, hash: &str| {
            node(
                id,
                "0:1",
                "ROUNDED_RECTANGLE",
                json!({"size": {"x": 40, "y": 20}, "fillPaints":
                    [{"type": "IMAGE", "imageScaleMode": "FIT", "image": {"hash": hash}}]}),
            )
        };
        let canvas = message(
            pages(vec![image("2:1", "ab12"), image("2:2", "ff")]),
            json!([]),
        );
        let packed = |canvas: Option<&[u8]>| {
            let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            let options = zip::write::SimpleFileOptions::default();
            for (name, data) in [
                ("canvas.fig", canvas),
                ("meta.json", Some(br#"{"file_name": "Tienda"}"#.as_slice())),
                ("images/ab12", Some(picture.get_ref())),
            ] {
                if let Some(data) = data {
                    writer.start_file(name, options).unwrap();
                    writer.write_all(data).unwrap();
                }
            }
            writer.finish().unwrap().into_inner()
        };
        let result = import("packed", &packed(Some(&canvas))).unwrap();
        assert_eq!(result.document.name, "Tienda");
        assert_eq!(result.document.assets.len(), 1);
        assert!(matches!(found(&result, "2:1").kind, NodeKind::Image { .. }));
        // The other is not there: it is said, and drawn gray.
        assert!(matches!(
            found(&result, "2:2").kind,
            NodeKind::Rectangle { .. }
        ));
        assert_eq!(result.report.warnings.len(), 1);

        let error = import("no-canvas", &packed(None)).unwrap_err();
        assert!(matches!(error, ImportError::InvalidFig(_)), "{error}");
    }

    #[test]
    fn damaged_files_are_rejected_without_panics() {
        let good = message(
            pages(vec![node(
                "2:1",
                "0:1",
                "FRAME",
                json!({"size": {"x": 3, "y": 4}}),
            )]),
            json!([]),
        );
        assert!(import("good", &good).is_ok());
        for length in [4, 9, 12, 15, 40, good.len() - 1] {
            assert!(import("cut", &good[..length]).is_err(), "{length}");
        }
        for index in 12..good.len() {
            let mut bytes = good.clone();
            bytes[index] ^= 0x55;
            // It may still be readable; it must only not break.
            let _ = translate(&bytes, None);
        }
        for other in [&b"fig-jam.\0\0\0\0"[..], b"PK\x03\x04nothing"] {
            assert!(matches!(
                import("other", other),
                Err(ImportError::InvalidFig(_))
            ));
        }
    }
}
