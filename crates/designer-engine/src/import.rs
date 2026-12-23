//! Import the supported subset of Figma files: `.fig` and structured JSON.

use crate::language::pick;
use crate::say;
use std::{
    collections::{HashMap, HashSet},
    error::Error,
    fmt, fs,
    io::{self, Read, Seek},
    path::{Path, PathBuf},
};

use designer_core::{
    Color, Document, MAX_NAME_CHARS, MAX_TEXT_CHARS, ModelError, Node, NodeId, NodeKind, Page,
    PageId, Placement, Rect, SharedNode,
};
use serde::Serialize;
use serde_json::Value;

use crate::{
    figma_fig::{self, PackedPictures},
    figma_gradient,
    figma_path::{self, Turn},
};

/// Largest source JSON accepted by the structured importer.
pub const MAX_IMPORT_BYTES: u64 = 64 * 1024 * 1024;
/// Largest number of source nodes accepted by one import.
pub const MAX_IMPORT_NODES: usize = 50_000;
/// Largest number of pages accepted by one import.
pub const MAX_IMPORT_PAGES: usize = 256;
const MAX_WARNINGS: usize = 10_000;
/// How far, in document units, an auto layout may place a layer from where
/// the source has it and still be kept.
const LAYOUT_TOLERANCE: f64 = 0.5;
/// What a picture that is not available looks like.
const MISSING_PICTURE: Color = Color::rgb(217, 217, 217);

/// Why a structured import could not be completed.
#[derive(Debug)]
pub enum ImportError {
    /// The source file could not be read.
    Io(io::Error),
    /// The source is not valid JSON.
    InvalidJson(String),
    /// The `.fig` file cannot be read, and why.
    InvalidFig(&'static str),
    /// The JSON does not contain a Figma document tree.
    MissingDocument,
    /// The source document has no pages.
    NoPages,
    /// A source limit was exceeded.
    TooLarge(&'static str),
    /// The imported model violates a document invariant.
    InvalidDocument(ModelError),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "could not read source: {error}"),
            Self::InvalidJson(error) => write!(f, "invalid source JSON: {error}"),
            Self::InvalidFig(reason) => write!(f, "{reason}"),
            Self::MissingDocument => write!(f, "source JSON has no Figma document tree"),
            Self::NoPages => write!(f, "source document has no pages"),
            Self::TooLarge(what) => write!(f, "source {what} exceeds the import limit"),
            Self::InvalidDocument(error) => write!(f, "imported document is invalid: {error}"),
        }
    }
}

impl Error for ImportError {}

impl From<io::Error> for ImportError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// A source node whose identity was mapped into the numeric document model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ImportMapping {
    /// ID in the source JSON.
    pub source_id: String,
    /// ID in the imported document.
    pub node: NodeId,
}

/// What a warning is about, to group them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Loss {
    /// Turned layers.
    Rotation,
    /// Interactions and transitions.
    Prototype,
    /// Pictures that are missing or cropped.
    Picture,
    /// Outlines.
    Shape,
    /// Colors and gradients.
    Fill,
    /// Lines around shapes.
    Stroke,
    /// Shadows, blurs and others.
    Effect,
    /// How a layer mixes with those below.
    Blend,
    /// Layers that cut others.
    Mask,
    /// Corners of different radii.
    Corner,
    /// Styles of the letters.
    Text,
    /// Auto layout.
    Layout,
    /// Instances without their component.
    Component,
    /// Values of the file that made no sense.
    Data,
}

/// A reported loss or normalization during import.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ImportWarning {
    /// What it is about.
    pub kind: Loss,
    /// The imported layer it affects, if it is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<NodeId>,
    /// Location in the source tree.
    pub source_path: String,
    /// What could not be represented exactly.
    pub detail: String,
}

/// Counts and details needed to review the import before saving it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    /// Source tree nodes visited.
    pub source_nodes: usize,
    /// Nodes represented in the destination.
    pub imported_nodes: usize,
    /// Stable source-to-destination identifier map.
    pub id_map: Vec<ImportMapping>,
    /// Unsupported data and approximations.
    pub warnings: Vec<ImportWarning>,
    /// Additional warnings omitted after reaching the in-memory report limit.
    pub omitted_warnings: usize,
}

/// Imported editable document plus its loss report.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportResult {
    /// Destination model.
    pub document: Document,
    /// Source mapping and unsupported-feature report.
    pub report: ImportReport,
}

/// Read a `.fig` or a structured JSON export from a local file. Which of
/// the two it is depends on its content, not on its name.
///
/// A `.fig` has its pictures inside. The JSON only names them: they are taken
/// from a folder beside it, called like the file with `-images` at the end,
/// or just `images`, where each PNG or JPEG is named after its `imageRef`.
pub fn import_figma_file(path: &Path) -> Result<ImportResult, ImportError> {
    let mut file = fs::File::open(path)?;
    let mut start = Vec::new();
    file.by_ref().take(8).read_to_end(&mut start)?;
    file.rewind()?;
    if figma_fig::is_fig(&start) {
        let (root, pictures) = figma_fig::open(file)?;
        let source = pictures.map_or(PictureSource::None, PictureSource::Packed);
        return import_tree(&root, source);
    }
    if file.metadata()?.len() > MAX_IMPORT_BYTES {
        return Err(ImportError::TooLarge("file"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_IMPORT_BYTES + 1).read_to_end(&mut bytes)?;
    let beside = |name: String| Some(path.with_file_name(name)).filter(|folder| folder.is_dir());
    let folder = path
        .file_stem()
        .and_then(|stem| beside(format!("{}-images", stem.to_string_lossy())))
        .or_else(|| beside("images".to_owned()));
    import(
        &bytes,
        folder.map_or(PictureSource::None, PictureSource::Folder),
    )
}

/// Parse a structured Figma JSON export, without its pictures.
pub fn import_figma_json(bytes: &[u8]) -> Result<ImportResult, ImportError> {
    import(bytes, PictureSource::None)
}

fn import(bytes: &[u8], pictures: PictureSource) -> Result<ImportResult, ImportError> {
    if bytes.len() as u64 > MAX_IMPORT_BYTES {
        return Err(ImportError::TooLarge("JSON"));
    }
    let root: Value = serde_json::from_slice(bytes)
        .map_err(|error| ImportError::InvalidJson(error.to_string()))?;
    import_tree(&root, pictures)
}

fn import_tree(root: &Value, pictures: PictureSource) -> Result<ImportResult, ImportError> {
    let document = root
        .get("document")
        .filter(|value| value.is_object())
        .ok_or(ImportError::MissingDocument)?;
    let source_pages = document
        .get("children")
        .and_then(Value::as_array)
        .ok_or(ImportError::MissingDocument)?;
    if source_pages.is_empty() {
        return Err(ImportError::NoPages);
    }
    if source_pages.len() > MAX_IMPORT_PAGES {
        return Err(ImportError::TooLarge("page count"));
    }

    let mut context = ImportContext {
        current: None,
        next_node: 1,
        report: ImportReport::default(),
        source_ids: HashSet::new(),
        instances: Vec::new(),
        styled: Vec::new(),
        pictures: Pictures {
            source: pictures,
            ..Default::default()
        },
        added: Vec::new(),
        turn: Turn::NONE,
    };
    let mut pages = Vec::with_capacity(source_pages.len());
    for (index, source_page) in source_pages.iter().enumerate() {
        if source_page.get("type").and_then(Value::as_str) != Some("CANVAS") {
            context.warn(
                Loss::Data,
                &format!("page-{index}"),
                pick(
                    "La entrada de página no está marcada como CANVAS.",
                    "The page entry is not marked as CANVAS.",
                )
                .to_owned(),
            );
        }
        let mut name = string(source_page, "name")
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| say!("Página {}", "Page {}", index + 1));
        if name.chars().count() > MAX_NAME_CHARS {
            context.warn(
                Loss::Data,
                &name,
                say!(
                    "El nombre de página se acortó a {MAX_NAME_CHARS} caracteres.",
                    "The page name was cut to {MAX_NAME_CHARS} characters."
                ),
            );
            name = name.chars().take(MAX_NAME_CHARS).collect();
        }
        let nodes = match source_page.get("children") {
            Some(children) => children
                .as_array()
                .map(|children| context.nodes(children, Placement::PAGE, &name))
                .transpose()?
                .unwrap_or_else(|| {
                    context.warn(
                        Loss::Data,
                        &name,
                        pick(
                            "La lista de nodos de la página no es válida y se omitió.",
                            "The page's list of nodes is not valid and was left out.",
                        )
                        .to_owned(),
                    );
                    Vec::new()
                }),
            None => Vec::new(),
        };
        pages.push(Page {
            id: PageId(index as u64 + 1),
            name,
            background: page_color(source_page),
            nodes,
            animation: Default::default(),
            prototype: Default::default(),
        });
    }
    // The API gives the name of the file beside its document.
    let mut name = [root, document]
        .into_iter()
        .filter_map(|value| string(value, "name"))
        .find(|name| !name.trim().is_empty())
        .unwrap_or_else(|| pick("Importación estructurada", "Structured import").to_owned());
    if name.chars().count() > MAX_NAME_CHARS {
        context.warn(
            Loss::Data,
            "document",
            say!(
                "El nombre del documento se acortó a {MAX_NAME_CHARS} caracteres.",
                "The document name was cut to {MAX_NAME_CHARS} characters."
            ),
        );
        name = name.chars().take(MAX_NAME_CHARS).collect();
    }
    let mut document = Document {
        assets: std::mem::take(&mut context.pictures.assets),
        fonts: Default::default(),
        styles: Default::default(),
        name,
        pages: pages.into_iter().map(Into::into).collect(),
        next_node_id: context.next_node,
    };
    context.keep_places(&mut document);
    context.resolve_components(&mut document);
    context.resolve_styles(&mut document, root);
    document.settle();
    document.validate().map_err(ImportError::InvalidDocument)?;
    Ok(ImportResult {
        document,
        report: context.report,
    })
}

struct ImportContext {
    /// The layer being read, which warnings are about.
    current: Option<NodeId>,
    next_node: u64,
    report: ImportReport,
    source_ids: HashSet<String>,
    /// Instances and the Figma id of their component, resolved at the end.
    instances: Vec<(NodeId, String)>,
    /// Layers that use a Figma style: layer, slot and Figma style id.
    styled: Vec<(NodeId, designer_core::StyleSlot, String)>,
    pictures: Pictures,
    /// Layers that are not in the source, with the id they would have there.
    added: Vec<(NodeId, String)>,
    /// How the layer being read is turned by the ones that hold it.
    turn: Turn,
}

/// Where the pictures of a file are.
#[derive(Default)]
enum PictureSource {
    #[default]
    None,
    Folder(PathBuf),
    Packed(PackedPictures),
}

/// The pictures of a file, read once each.
#[derive(Default)]
struct Pictures {
    source: PictureSource,
    found: HashMap<String, Result<designer_core::AssetId, String>>,
    assets: std::collections::BTreeMap<designer_core::AssetId, designer_core::ImageAsset>,
}

impl Pictures {
    /// The picture a file calls `reference`, or why there is none.
    fn get(&mut self, reference: &str) -> Result<designer_core::AssetId, String> {
        if let Some(found) = self.found.get(reference) {
            return found.clone();
        }
        let found = self.read(reference);
        self.found.insert(reference.to_owned(), found.clone());
        found
    }

    fn read(&mut self, reference: &str) -> Result<designer_core::AssetId, String> {
        // The name comes from the file: it must not lead out of the folder.
        let plain = !reference.is_empty()
            && reference.len() <= 200
            && reference
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_');
        let limit = designer_core::MAX_IMAGE_BYTES as u64 + 1;
        let failed = |error: &dyn fmt::Display| {
            say!(
                "No se pudo usar la imagen {reference}: {error}",
                "The picture {reference} could not be used: {error}"
            )
        };
        let bytes = match &mut self.source {
            _ if !plain => None,
            PictureSource::None => None,
            PictureSource::Packed(pictures) => {
                Some(pictures.read(reference, limit).ok_or_else(|| {
                    say!(
                        "El archivo no trae la imagen {reference}; se dibuja un recuadro gris.",
                        "The file does not have the picture {reference}; a gray box is drawn."
                    )
                })?)
            }
            PictureSource::Folder(folder) => ["png", "jpg", "jpeg", ""]
                .iter()
                .map(|extension| folder.join(reference).with_extension(extension))
                .find(|path| path.is_file())
                .map(|path| {
                    let mut bytes = Vec::new();
                    fs::File::open(path)
                        .and_then(|file| file.take(limit).read_to_end(&mut bytes))
                        .map(|_| bytes)
                })
                .transpose()
                .map_err(|error| failed(&error))?,
        }
        .ok_or_else(|| {
            say!(
                "Falta la imagen {reference} en la carpeta «images» junto al archivo; se dibuja un recuadro gris.",
                "The picture {reference} is missing from the “images” folder beside the file; a gray box is drawn."
            )
        })?;
        let (id, asset) = designer_core::images::inspect(&bytes).map_err(|e| failed(&e))?;
        if !self.assets.contains_key(&id) && self.assets.len() >= designer_core::MAX_ASSETS {
            return Err(failed(&pick("hay demasiadas", "there are too many")));
        }
        self.assets.insert(id.clone(), asset);
        Ok(id)
    }
}

impl ImportContext {
    fn text_style(&mut self, source: &Value, path: &str) -> designer_core::TextStyle {
        use designer_core::{LineHeight, TextAlign, TextSizing, TextStyle};
        let value = &source["style"];
        let mut style = TextStyle::default();
        if let Some(family) = value["fontFamily"].as_str() {
            if family.trim().is_empty() {
                self.warn(
                    Loss::Text,
                    path,
                    pick(
                        "Una familia de fuente vacía se reemplazó por Segoe UI.",
                        "Empty font family replaced with Segoe UI.",
                    )
                    .into(),
                );
            } else {
                style.family = family.chars().take(200).collect();
                if family.chars().count() > 200 {
                    self.warn(
                        Loss::Text,
                        path,
                        pick(
                            "El nombre de la fuente se acortó a 200 caracteres.",
                            "Font family truncated to 200 characters.",
                        )
                        .into(),
                    );
                }
            }
        }
        let mut number = |key: &str, default: f64, min: f64, max: f64| {
            let v = value[key].as_f64().unwrap_or(default);
            let clamped = v.clamp(min, max);
            if clamped != v {
                self.warn(
                    Loss::Data,
                    path,
                    say!(
                        "El estilo de texto {key} se limitó a {min}..={max}.",
                        "Text style {key} clamped to {min}..={max}."
                    ),
                );
            }
            clamped
        };
        style.size = number("fontSize", 16.0, 1.0, 1000.0);
        style.weight = number("fontWeight", 400.0, 1.0, 1000.0).round() as u16;
        style.letter_spacing = number("letterSpacing", 0.0, -1000.0, 1000.0);
        style.line_height = match value["lineHeightUnit"].as_str() {
            Some("AUTO") => LineHeight::Auto,
            Some("FONT_SIZE_%") => {
                LineHeight::Percent(number("lineHeightPercentFontSize", 100.0, 1.0, 1000.0))
            }
            _ if value["lineHeightPx"].is_number() => {
                LineHeight::Pixels(number("lineHeightPx", 16.0, 1.0, 10000.0))
            }
            _ if value["lineHeightPercentFontSize"].is_number() => {
                LineHeight::Percent(number("lineHeightPercentFontSize", 100.0, 1.0, 1000.0))
            }
            _ => LineHeight::Auto,
        };
        style.italic = value["italic"].as_bool().unwrap_or(false);
        style.align = match value["textAlignHorizontal"].as_str() {
            Some("CENTER") => TextAlign::Center,
            Some("RIGHT") => TextAlign::Right,
            Some("JUSTIFIED") => TextAlign::Justify,
            _ => TextAlign::Left,
        };
        style.sizing = match value["textAutoResize"]
            .as_str()
            .or_else(|| source["textAutoResize"].as_str())
        {
            Some("WIDTH_AND_HEIGHT") => TextSizing::AutoWidth,
            Some("HEIGHT") => TextSizing::AutoHeight,
            _ => TextSizing::Fixed,
        };
        style
    }
    fn nodes(
        &mut self,
        source_nodes: &[Value],
        parent: Placement,
        parent_path: &str,
    ) -> Result<Vec<SharedNode>, ImportError> {
        source_nodes
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let source_id = string(source, "id")
                    .unwrap_or_else(|| format!("generated-node-{}", self.next_node));
                let name = string(source, "name")
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or_else(|| say!("Capa {}", "Layer {}", index + 1));
                if string(source, "name").is_none_or(|name| name.trim().is_empty()) {
                    self.warn(
                        Loss::Data,
                        parent_path,
                        pick(
                            "Una capa sin nombre recibió un nombre generado.",
                            "A layer without a name got a generated one.",
                        )
                        .to_owned(),
                    );
                }
                let source_path = limited_path(parent_path, &name);
                self.node(source, parent, &source_path, source_id, name)
                    .map(SharedNode::from)
            })
            .collect()
    }

    fn node(
        &mut self,
        source: &Value,
        parent: Placement,
        source_path: &str,
        source_id: String,
        mut name: String,
    ) -> Result<Node, ImportError> {
        self.report.source_nodes += 1;
        if self.report.source_nodes > MAX_IMPORT_NODES {
            return Err(ImportError::TooLarge("node count"));
        }
        if !self.source_ids.insert(source_id.clone()) {
            self.warn(
                Loss::Data,
                source_path,
                say!(
                    "El identificador de origen {source_id:?} está repetido.",
                    "The source identifier {source_id:?} is repeated."
                ),
            );
        }
        let id = NodeId(self.next_node);
        self.next_node = self
            .next_node
            .checked_add(1)
            .ok_or(ImportError::TooLarge("node identifier"))?;
        let outer = self.current.replace(id);
        self.report.imported_nodes += 1;
        let own_id = source_id.clone();
        self.report.id_map.push(ImportMapping {
            source_id,
            node: id,
        });
        if name.chars().count() > MAX_NAME_CHARS {
            self.warn(
                Loss::Data,
                source_path,
                say!(
                    "El nombre se acortó a {MAX_NAME_CHARS} caracteres.",
                    "The name was cut to {MAX_NAME_CHARS} characters."
                ),
            );
            name = name.chars().take(MAX_NAME_CHARS).collect();
        }

        let kind_name = string(source, "type").unwrap_or_default();
        let kind = match kind_name.as_str() {
            "FRAME" | "COMPONENT" | "INSTANCE" | "COMPONENT_SET" | "SECTION" => NodeKind::Frame {
                clips_content: source
                    .get("clipsContent")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                corner_radius: self.corner_radius(source, source_path),
            },
            "GROUP" => NodeKind::Group,
            "RECTANGLE" => NodeKind::Rectangle {
                corner_radius: self.corner_radius(source, source_path),
            },
            "ELLIPSE" => NodeKind::Ellipse,
            "TEXT" => {
                if source.get("characterStyleOverrides").is_some() {
                    self.warn(
                        Loss::Text,
                        source_path,
                        pick(
                            "Los estilos por carácter no se importan.",
                            "Per-character text style overrides are not imported.",
                        )
                        .to_owned(),
                    );
                }
                let mut content = string(source, "characters").unwrap_or_default();
                if content.chars().count() > MAX_TEXT_CHARS {
                    self.warn(
                        Loss::Text,
                        source_path,
                        say!(
                            "El texto se acortó a {MAX_TEXT_CHARS} caracteres.",
                            "The text was cut to {MAX_TEXT_CHARS} characters."
                        ),
                    );
                    content = content.chars().take(MAX_TEXT_CHARS).collect();
                }
                NodeKind::Text {
                    content,
                    style: self.text_style(source, source_path),
                }
            }
            "DOCUMENT" | "CANVAS" => {
                return Err(ImportError::MissingDocument);
            }
            // Its outline is read below, once the colors are known.
            _ => NodeKind::Group,
        };
        let effects = self.effects(source, source_path);
        if source
            .get("blendMode")
            .and_then(Value::as_str)
            .is_some_and(|mode| mode != "NORMAL")
        {
            self.warn(
                Loss::Blend,
                source_path,
                pick(
                    "El modo de fusión no se importa.",
                    "The blend mode is not imported.",
                )
                .to_owned(),
            );
        }
        if source.get("isMask").and_then(Value::as_bool) == Some(true) {
            self.warn(
                Loss::Mask,
                source_path,
                pick(
                    "Las máscaras no se importan; el recorte de contenido ya se importa.",
                    "Masks are not imported; clipping of content is.",
                )
                .to_owned(),
            );
        }
        if source.get("opacity").is_some() && number(source, "opacity").is_none() {
            self.warn(
                Loss::Data,
                source_path,
                pick(
                    "La opacidad no es numérica y se reemplazó por 1.",
                    "The opacity is not a number and was replaced with 1.",
                )
                .to_owned(),
            );
        }
        let drawn = !matches!(
            kind_name.as_str(),
            "FRAME"
                | "COMPONENT"
                | "INSTANCE"
                | "COMPONENT_SET"
                | "SECTION"
                | "GROUP"
                | "TEXT"
                | "RECTANGLE"
                | "ELLIPSE"
        );
        let own_turn = own_turn(source);
        let outer_turn = self.turn;
        let turn = outer_turn.after(own_turn);
        // Layers in a group are placed from the frame that holds the group.
        if !matches!(kind_name.as_str(), "GROUP" | "BOOLEAN_OPERATION") {
            self.turn = turn;
        }
        let (mut place, rest) = self.seen(source, parent, turn, source_path);
        // What is left once it is turned: the ones that are drawn have it in
        // their outline, and in most of the others it does not show.
        let shows = match kind_name.as_str() {
            "RECTANGLE" | "ELLIPSE" => pictured(source),
            "TEXT" => true,
            _ => pictured(source) || string(source, "layoutMode").is_some_and(|m| m != "NONE"),
        };
        let lost = match &rest {
            Rest::None => false,
            Rest::Mirror(_) => shows && !drawn,
            Rest::Whole(_) => !drawn,
        };
        let rest = rest.turn();
        if lost {
            self.warn(
                Loss::Rotation,
                source_path,
                pick(
                    "El reflejo o la inclinación de la capa no se importa.",
                    "The mirroring or the slant of the layer is not imported.",
                )
                .to_owned(),
            );
        }
        let mut bounds = place.area;
        let picture = self.picture(source, source_path);
        let area = source
            .get("size")
            .and_then(|size| Some((number(size, "x")?, number(size, "y")?)))
            .unwrap_or((bounds.width, bounds.height));
        let (mut fill, mut gradient) =
            self.fill(source, source_path, picture.is_some(), (area, rest));
        let mut stroke = source
            .get("strokes")
            .and_then(Value::as_array)
            .and_then(|paints| {
                let paint = paints.iter().find(|paint| {
                    paint.get("visible").and_then(Value::as_bool) != Some(false)
                        && paint.get("type").and_then(Value::as_str) == Some("SOLID")
                })?;
                let (width, sides) = stroke_sides(source)?;
                let color = paint.get("color")?;
                let component =
                    |key| number(color, key).map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                let stroke = designer_core::Stroke {
                    width,
                    color: Color {
                        r: component("r")?,
                        g: component("g")?,
                        b: component("b")?,
                        a: (number(color, "a").unwrap_or(1.0).clamp(0.0, 1.0)
                            * number(paint, "opacity").unwrap_or(1.0).clamp(0.0, 1.0)
                            * 255.0)
                            .round() as u8,
                    },
                    align: stroke_align(source),
                    sides,
                };
                stroke.is_valid().then_some(stroke)
            });
        if source
            .get("strokes")
            .and_then(Value::as_array)
            .is_some_and(|s| !s.is_empty())
            && stroke.is_none()
        {
            self.warn(
                Loss::Stroke,
                source_path,
                pick(
                    "No se encontró un trazo sólido compatible con un grosor válido.",
                    "No supported solid stroke with a valid strokeWeight was found.",
                )
                .to_owned(),
            );
        }
        self.warn_lost(source, source_path);
        if source["interactions"]
            .as_array()
            .is_some_and(|all| !all.is_empty())
            || source["transitionNodeID"].is_string()
        {
            self.warn(
                Loss::Prototype,
                source_path,
                pick(
                    "Las interacciones del prototipo no se importan.",
                    "The interactions of the prototype are not imported.",
                )
                .to_owned(),
            );
        }
        let mut opacity = match number(source, "opacity") {
            Some(opacity) if opacity.is_finite() => {
                if !(0.0..=1.0).contains(&opacity) {
                    self.warn(
                        Loss::Data,
                        source_path,
                        pick(
                            "La opacidad se limitó al intervalo 0–1.",
                            "The opacity was limited to 0–1.",
                        )
                        .to_owned(),
                    );
                }
                opacity.clamp(0.0, 1.0)
            }
            Some(_) => {
                self.warn(
                    Loss::Data,
                    source_path,
                    pick(
                        "La opacidad inválida se reemplazó por 1.",
                        "The invalid opacity was replaced with 1.",
                    )
                    .to_owned(),
                );
                1.0
            }
            None => 1.0,
        };
        let visible = source
            .get("visible")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        if source
            .get("visible")
            .is_some_and(|visible| !visible.is_boolean())
        {
            self.warn(
                Loss::Data,
                source_path,
                pick(
                    "El valor visible no es booleano y se reemplazó por verdadero.",
                    "The visible value is not a boolean and was replaced with true.",
                )
                .to_owned(),
            );
        }
        let locked = source
            .get("locked")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut kind = kind;
        let mut outlined = false;
        if drawn {
            match self.outline(source, bounds, rest, stroke.is_some()) {
                Some(outline) => {
                    outlined = true;
                    kind = NodeKind::Path { path: outline.path };
                    bounds = Rect::new(
                        bounds.x + outline.bounds.x,
                        bounds.y + outline.bounds.y,
                        outline.bounds.width,
                        outline.bounds.height,
                    );
                    place.area = place.turn().carried(bounds);
                    match outline.paint {
                        OutlinePaint::Shape => {}
                        OutlinePaint::Line => (fill, gradient) = (None, None),
                        // The outline is the stroke itself.
                        OutlinePaint::Stroke => {
                            fill = stroke.take().map(|stroke| stroke.color);
                            gradient = None;
                        }
                    }
                    if let Some(stroke) = &mut stroke {
                        if stroke.align != designer_core::StrokeAlign::Center {
                            self.warn(Loss::Stroke,
                                source_path,
                                pick(
                                    "El trazo de esta forma se dibuja centrado en su borde.",
                                    "The stroke of this shape is drawn centered on its edge.",
                                )
                                .to_owned(),
                            );
                        }
                        stroke.align = Default::default();
                        stroke.sides = Default::default();
                    }
                }
                // Nothing would be seen of it either.
                None if fill.is_none() && stroke.is_none() => {}
                None => self.warn(Loss::Shape,
                    source_path,
                    say!(
                        "El archivo no trae el dibujo de {kind_name:?} y queda como grupo vacío. Expórtalo con geometry=paths.",
                        "The file does not have the drawing of {kind_name:?}, which stays as an empty group. Export it with geometry=paths."
                    ),
                ),
            }
        }
        // A picture is a layer of its own; in a frame, the first one.
        let mut behind = None;
        if let Some(picture) = picture {
            match picture.asset {
                Some(asset) if matches!(kind, NodeKind::Rectangle { .. } | NodeKind::Ellipse) => {
                    if matches!(kind, NodeKind::Ellipse)
                        && (bounds.width - bounds.height).abs() > 1.0
                    {
                        self.warn(
                            Loss::Picture,
                            source_path,
                            pick(
                                "La imagen de este óvalo se recorta con extremos redondos.",
                                "The picture of this oval is cut with round ends.",
                            )
                            .to_owned(),
                        );
                    }
                    kind = NodeKind::Image {
                        asset,
                        scale_mode: picture.scale_mode,
                        corner_radius: kind
                            .corner_radius()
                            .unwrap_or(bounds.width.min(bounds.height) / 2.0),
                    };
                    (fill, gradient) = (None, None);
                    opacity *= picture.opacity;
                }
                Some(asset) if matches!(kind, NodeKind::Frame { .. }) => {
                    behind = Some((
                        NodeKind::Image {
                            asset,
                            scale_mode: picture.scale_mode,
                            corner_radius: kind.corner_radius().unwrap_or(0.0),
                        },
                        picture.opacity,
                    ));
                }
                found => {
                    if found.is_some() {
                        self.warn(
                            Loss::Picture,
                            source_path,
                            pick(
                                "Una imagen dentro de esta forma no se importa; queda en gris.",
                                "A picture inside this shape is not imported; it stays gray.",
                            )
                            .to_owned(),
                        );
                    }
                    if !matches!(kind, NodeKind::Group) {
                        gradient = None;
                        fill = Some(Color {
                            a: (picture.opacity * 255.0).round() as u8,
                            ..MISSING_PICTURE
                        });
                    }
                }
            }
        }
        let frame = matches!(kind, NodeKind::Frame { .. });
        let mut layout = designer_core::NodeLayout {
            auto: if frame {
                self.auto_layout(source, source_path)
            } else {
                None
            },
            ..Default::default()
        };
        self.constraints(source, &mut layout);
        let component = match kind_name.as_str() {
            "COMPONENT" => Some(designer_core::ComponentRole::Main {
                properties: Default::default(),
            }),
            "COMPONENT_SET" => Some(designer_core::ComponentRole::Set),
            "INSTANCE" => {
                match string(source, "componentId") {
                    Some(component) => self.instances.push((id, component)),
                    None => self.warn(
                        Loss::Component,
                        source_path,
                        pick(
                            "La instancia no indica su componente y se importó como marco.",
                            "The instance does not say its component and was imported as a frame.",
                        )
                        .to_owned(),
                    ),
                }
                None
            }
            _ => None,
        };
        for (key, slot) in [
            ("fill", designer_core::StyleSlot::Fill),
            ("fills", designer_core::StyleSlot::Fill),
            ("stroke", designer_core::StyleSlot::Stroke),
            ("strokes", designer_core::StyleSlot::Stroke),
            ("text", designer_core::StyleSlot::Text),
        ] {
            if let Some(style) = source["styles"][key].as_str() {
                self.styled.push((id, slot, style.to_owned()));
            }
        }
        let (bounds, rotation) = parent.relative(place);
        let rotation = rounded(rotation);
        let children = match source.get("children") {
            // Already part of its outline.
            Some(_) if outlined => Vec::new(),
            Some(value) => value
                .as_array()
                .map(|children| self.nodes(children, place, source_path))
                .transpose()?
                .unwrap_or_else(|| {
                    self.warn(
                        Loss::Data,
                        source_path,
                        pick(
                            "La lista de nodos hijos no es válida y se omitió.",
                            "The list of child nodes is not valid and was left out.",
                        )
                        .to_owned(),
                    );
                    Vec::new()
                }),
            None => Vec::new(),
        };
        self.turn = outer_turn;
        self.current = outer;
        let mut children = children;
        if let (Some(auto), Some(sources)) = (layout.auto, source["children"].as_array()) {
            for (child, child_source) in children.iter_mut().zip(sources) {
                child_fill(&mut child.layout, auto.direction, child_source);
            }
        }
        if let Some((kind, opacity)) = behind {
            let picture = NodeId(self.next_node);
            self.next_node = self
                .next_node
                .checked_add(1)
                .ok_or(ImportError::TooLarge("node identifier"))?;
            self.added.push((picture, format!("{own_id}{PICTURE_ID}")));
            children.insert(
                0,
                SharedNode::from(Node {
                    mark: None,
                    id: picture,
                    name: pick("Imagen de fondo", "Background picture").to_owned(),
                    kind,
                    bounds: Rect::new(0.0, 0.0, bounds.width, bounds.height),
                    fill: None,
                    gradient: None,
                    effects: Vec::new(),
                    stroke: None,
                    opacity,
                    visible: true,
                    locked: false,
                    rotation: 0.0,
                    layout: designer_core::NodeLayout {
                        horizontal: designer_core::HorizontalConstraint::LeftRight,
                        vertical: designer_core::VerticalConstraint::TopBottom,
                        absolute: true,
                        ..Default::default()
                    },
                    component: None,
                    styles: Default::default(),
                    children: Vec::new(),
                }),
            );
        }
        let group = matches!(kind, NodeKind::Group);
        Ok(Node {
            mark: None,
            stroke: stroke.filter(|_| !group),
            id,
            name,
            kind,
            bounds,
            rotation,
            fill,
            gradient: gradient.filter(|_| !group),
            effects,
            opacity,
            visible,
            locked,
            styles: Default::default(),
            layout,
            component,
            children,
        })
    }

    /// The shadows and blurs of a layer. Hidden ones are left out.
    fn effects(&mut self, source: &Value, path: &str) -> Vec<designer_core::Effect> {
        use designer_core::{Effect, EffectKind, MAX_EFFECTS, effects};
        let mut lost = false;
        let mut found: Vec<Effect> = source["effects"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|effect| effect["visible"].as_bool() != Some(false))
            .filter_map(|effect| {
                let kind = match effect["type"].as_str() {
                    Some("DROP_SHADOW") => EffectKind::DropShadow,
                    Some("INNER_SHADOW") => EffectKind::InnerShadow,
                    // The name in `.fig` files, and everywhere else.
                    Some("FOREGROUND_BLUR" | "LAYER_BLUR") => EffectKind::LayerBlur,
                    Some("BACKGROUND_BLUR") => EffectKind::BackgroundBlur,
                    _ => {
                        lost = true;
                        return None;
                    }
                };
                let reach = |value: Option<f64>| {
                    let most = effects::MAX_SHADOW_REACH;
                    value.unwrap_or(0.0).clamp(-most, most)
                };
                let part = |key: &str, usual: f64| {
                    let value = number(&effect["color"], key).unwrap_or(usual);
                    (value.clamp(0.0, 1.0) * 255.0).round() as u8
                };
                Some(Effect {
                    blur: number(effect, "radius")
                        .unwrap_or(0.0)
                        .clamp(0.0, effects::MAX_BLUR),
                    color: designer_core::Color {
                        r: part("r", 0.0),
                        g: part("g", 0.0),
                        b: part("b", 0.0),
                        a: part("a", 1.0),
                    },
                    x: reach(number(&effect["offset"], "x")),
                    y: reach(number(&effect["offset"], "y")),
                    spread: reach(number(effect, "spread")),
                    ..Effect::new(kind)
                })
            })
            .collect();
        lost |= found.len() > MAX_EFFECTS;
        found.truncate(MAX_EFFECTS);
        if lost {
            self.warn(
                Loss::Effect,
                path,
                pick(
                    "Solo se importan sombras y desenfoques, hasta ocho por capa.",
                    "Only shadows and blurs are imported, up to eight per layer.",
                )
                .to_owned(),
            );
        }
        found
    }

    /// The one radius of a layer's corners.
    fn corner_radius(&mut self, source: &Value, source_path: &str) -> f64 {
        let corner_radius = number(source, "cornerRadius").unwrap_or(0.0);
        let corners: Vec<f64> = source["rectangleCornerRadii"]
            .as_array()
            .map(|corners| corners.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default();
        if corners.iter().any(|corner| *corner != corners[0]) {
            self.warn(
                Loss::Corner,
                source_path,
                pick(
                    "Las esquinas tienen radios distintos; se usa el mayor en todas.",
                    "The corners have different radii; the largest is used for all.",
                )
                .to_owned(),
            );
        }
        let corner_radius = corners.iter().copied().fold(corner_radius, f64::max);
        if source.get("cornerRadius").is_some() && number(source, "cornerRadius").is_none() {
            self.warn(
                Loss::Data,
                source_path,
                pick(
                    "El radio de esquina no es numérico y se reemplazó por cero.",
                    "The corner radius is not a number and was replaced with zero.",
                )
                .to_owned(),
            );
        }
        if corner_radius < 0.0 {
            self.warn(
                Loss::Data,
                source_path,
                pick(
                    "El radio negativo de esquina se limitó a cero.",
                    "The negative corner radius was limited to zero.",
                )
                .to_owned(),
            );
        }
        corner_radius.max(0.0)
    }

    /// The picture painted on top of a layer's fills, if it is one.
    fn picture(&mut self, source: &Value, path: &str) -> Option<Picture> {
        use designer_core::ImageScaleMode;
        let paint = source["fills"]
            .as_array()?
            .iter()
            .rfind(|paint| paint["visible"].as_bool() != Some(false))
            .filter(|paint| paint["type"].as_str() == Some("IMAGE"))?;
        let scale_mode = match paint["scaleMode"].as_str() {
            Some("FIT") => ImageScaleMode::Fit,
            Some("STRETCH") => ImageScaleMode::Stretch,
            Some("TILE") => {
                self.warn(
                    Loss::Picture,
                    path,
                    pick(
                        "La imagen en mosaico se importa cubriendo la capa.",
                        "The tiled picture is imported covering the layer.",
                    )
                    .to_owned(),
                );
                ImageScaleMode::Fill
            }
            _ => ImageScaleMode::Fill,
        };
        if paint["imageTransform"].is_array() || paint["filters"].is_object() {
            self.warn(
                Loss::Picture,
                path,
                pick(
                    "El recorte y los ajustes de la imagen no se importan.",
                    "The crop and the adjustments of the picture are not imported.",
                )
                .to_owned(),
            );
        }
        let reference = paint["imageRef"].as_str().unwrap_or_default();
        let asset = match self.pictures.get(reference) {
            Ok(asset) => Some(asset),
            Err(reason) => {
                self.warn(Loss::Picture, path, reason);
                None
            }
        };
        Some(Picture {
            asset,
            scale_mode,
            opacity: number(paint, "opacity").unwrap_or(1.0).clamp(0.0, 1.0),
        })
    }

    /// The outline of a vector, line, star or combined shape.
    ///
    /// The REST API gives `fillGeometry` and `strokeGeometry`; the plugin
    /// API, `vectorPaths`.
    fn outline(&self, source: &Value, bounds: Rect, turn: Turn, stroked: bool) -> Option<Outline> {
        let list = |key: &str| -> Vec<&Value> {
            source[key]
                .as_array()
                .map(|paths| paths.iter().collect())
                .unwrap_or_default()
        };
        let filled = source["fills"].as_array().is_some_and(|paints| {
            paints
                .iter()
                .any(|paint| paint["visible"].as_bool() != Some(false))
        });
        let vector = list("vectorPaths");
        let area = list("fillGeometry");
        let line = list("strokeGeometry");
        let size = source
            .get("size")
            .and_then(|size| Some((number(size, "x")?, number(size, "y")?)));
        let straight = source["type"].as_str() == Some("LINE");
        let length = size.map_or(bounds.width.hypot(bounds.height), |size| size.0);
        let line_data = format!("M 0 0 L {length} 0");
        let (paths, paint): (Vec<&Value>, _) = if !vector.is_empty() {
            let fills = vector
                .iter()
                .any(|path| path["windingRule"].as_str() != Some("NONE"));
            let paint = if fills {
                OutlinePaint::Shape
            } else {
                OutlinePaint::Line
            };
            (vector, paint)
        } else if filled && !area.is_empty() {
            (area, OutlinePaint::Shape)
        } else if stroked && !line.is_empty() {
            (line, OutlinePaint::Stroke)
        } else if straight {
            (Vec::new(), OutlinePaint::Line)
        } else if !area.is_empty() {
            (area, OutlinePaint::Shape)
        } else {
            return None;
        };
        let even_odd = paths
            .iter()
            .any(|path| path["windingRule"].as_str() == Some("EVENODD"));
        let data: Vec<&str> = if paths.is_empty() {
            vec![&line_data]
        } else {
            paths
                .iter()
                .filter_map(|path| path["data"].as_str().or_else(|| path["path"].as_str()))
                .collect()
        };
        let placed = figma_path::place(&data, even_odd, turn, size, (bounds.width, bounds.height))?;
        Some(Outline {
            path: placed.path,
            bounds: placed.bounds,
            paint,
        })
    }

    /// Say what a layer has that would otherwise be lost in silence.
    fn warn_lost(&mut self, source: &Value, path: &str) {
        let style = &source["style"];
        let set = |value: &Value, plain: &str| value.as_str().is_some_and(|value| value != plain);
        if set(&style["textDecoration"], "NONE") {
            self.warn(
                Loss::Text,
                path,
                pick(
                    "El subrayado y el tachado no se importan.",
                    "Underlining and strikethrough are not imported.",
                )
                .to_owned(),
            );
        }
        if set(&style["textCase"], "ORIGINAL") {
            self.warn(
                Loss::Text,
                path,
                pick(
                    "El cambio automático a mayúsculas o minúsculas no se importa.",
                    "Automatic upper or lower case is not imported.",
                )
                .to_owned(),
            );
        }
        if source["strokeDashes"]
            .as_array()
            .is_some_and(|dashes| !dashes.is_empty())
        {
            self.warn(
                Loss::Stroke,
                path,
                pick(
                    "El trazo discontinuo se importa continuo.",
                    "The dashed stroke is imported as a solid line.",
                )
                .to_owned(),
            );
        }
        let sides: Vec<f64> = ["top", "right", "bottom", "left"]
            .iter()
            .filter_map(|side| number(&source["individualStrokeWeights"], side))
            .filter(|width| *width > 0.0)
            .collect();
        if sides.iter().any(|width| *width != sides[0]) {
            self.warn(
                Loss::Stroke,
                path,
                pick(
                    "Los bordes de cada lado tienen grosores distintos; se usa el mayor.",
                    "The sides have borders of different widths; the largest is used.",
                )
                .to_owned(),
            );
        }
    }

    /// Adapt the layouts that would move layers from where the source has
    /// them: it may have rules this one does not.
    fn keep_places(&mut self, document: &mut Document) {
        use designer_core::layout::{LayoutLoss, keep_placed};
        for page in &mut document.pages {
            for (frame, loss) in keep_placed(&mut page.nodes, LAYOUT_TOLERANCE) {
                let name = page
                    .node(frame)
                    .map(|node| node.name.clone())
                    .unwrap_or_default();
                let detail = match loss {
                    LayoutLoss::Hug => pick(
                        "El marco se importa con tamaño fijo: ya no se ajusta a su contenido.",
                        "The frame is imported with a fixed size: it no longer fits its content.",
                    ),
                    LayoutLoss::Auto => pick(
                        "Su auto layout movería las capas, así que se importan con su posición fija.",
                        "Its auto layout would move the layers, so they are imported with fixed positions.",
                    ),
                };
                self.current = Some(frame);
                self.warn(Loss::Layout, &name, detail.to_owned());
            }
        }
    }

    /// Where a layer turned by `turn` is on the page, and what a rotation
    /// leaves out of it.
    fn seen(
        &mut self,
        source: &Value,
        parent: Placement,
        turn: Turn,
        path: &str,
    ) -> (Placement, Rest) {
        let around = self.around(source, parent, path);
        let straight = Placement {
            area: around,
            angle: 0.0,
        };
        if turn.is_none() {
            return (straight, Rest::None);
        }
        let Some((angle, mirror)) = turned(turn) else {
            return (straight, Rest::Whole(turn));
        };
        let rest = mirror.map_or(Rest::None, Rest::Mirror);
        if angle == 0.0 {
            return (straight, rest);
        }
        let Some((width, height)) = own_size(source, around, angle) else {
            return (straight, Rest::Whole(turn));
        };
        let (x, y) = around.center();
        let area = Rect::new(x - width / 2.0, y - height / 2.0, width, height);
        (Placement { area, angle }, rest)
    }

    /// The straight box around a layer, on the page.
    fn around(&mut self, source: &Value, parent: Placement, path: &str) -> Rect {
        let absolute = source.get("absoluteBoundingBox");
        let read = |key| absolute.and_then(|bounds| number(bounds, key));
        match (read("x"), read("y"), read("width"), read("height")) {
            (Some(x), Some(y), Some(width), Some(height))
                if [x, y, width, height].iter().all(|value| value.is_finite())
                    && width >= 0.0
                    && height >= 0.0 =>
            {
                Rect::new(x, y, width, height)
            }
            _ => {
                self.warn(
                    Loss::Data,
                    path,
                    pick(
                        "No hay límites absolutos válidos; se usa un marco de 100 × 100.",
                        "There are no valid absolute bounds; a 100 × 100 box is used.",
                    )
                    .to_owned(),
                );
                parent.inside(Rect::new(0.0, 0.0, 100.0, 100.0), 0.0).area
            }
        }
    }

    /// The color of a layer and, over it, its gradient. That one depends on
    /// what the layer measures and how it is turned.
    fn fill(
        &mut self,
        source: &Value,
        path: &str,
        pictured: bool,
        (size, turn): ((f64, f64), Turn),
    ) -> (Option<Color>, Option<designer_core::Gradient>) {
        let skipped = |paint: &Value| pictured && string(paint, "type").as_deref() == Some("IMAGE");
        let Some(fills) = source.get("fills") else {
            return (None, None);
        };
        let Some(paints) = fills.as_array() else {
            self.warn(
                Loss::Data,
                path,
                pick(
                    "La lista de rellenos no es válida y se omitió.",
                    "The list of fills is not valid and was left out.",
                )
                .to_owned(),
            );
            return (None, None);
        };
        let visible_paints = paints
            .iter()
            .filter(|paint| paint.get("visible").and_then(Value::as_bool) != Some(false))
            .filter(|paint| !skipped(paint))
            .count();
        if visible_paints > 1 {
            self.warn(
                Loss::Fill,
                path,
                pick(
                    "Solo se importa un relleno visible; los siguientes se descartan.",
                    "Only one visible fill is imported; the rest are dropped.",
                )
                .to_owned(),
            );
        }
        for paint in paints {
            if paint.get("visible").and_then(Value::as_bool) == Some(false) || skipped(paint) {
                continue;
            }
            if paint
                .get("visible")
                .is_some_and(|visible| !visible.is_boolean())
            {
                self.warn(
                    Loss::Data,
                    path,
                    pick(
                        "La visibilidad del relleno no es booleana y se trató como visible.",
                        "The visibility of the fill is not a boolean and was taken as visible.",
                    )
                    .to_owned(),
                );
            }
            if let Some(fitted) = figma_gradient::read(paint, size, turn) {
                if !fitted.exact {
                    self.warn(Loss::Fill,
                        path,
                        pick(
                            "El degradado se importa aproximado y puede verse algo distinto.",
                            "The gradient is imported approximately and may look a little different.",
                        )
                        .to_owned(),
                    );
                }
                return (Some(fitted.gradient.first_color()), Some(fitted.gradient));
            }
            if string(paint, "type").as_deref() != Some("SOLID") {
                self.warn(
                    Loss::Fill,
                    path,
                    pick(
                        "Se omitió un relleno que no es de color sólido.",
                        "A fill that is not a solid color was left out.",
                    )
                    .to_owned(),
                );
                continue;
            }
            let Some(color) = paint.get("color") else {
                self.warn(
                    Loss::Data,
                    path,
                    pick(
                        "Un relleno sólido no tiene color válido.",
                        "A solid fill has no valid color.",
                    )
                    .to_owned(),
                );
                continue;
            };
            if ["r", "g", "b"]
                .iter()
                .any(|key| number(color, key).is_none())
            {
                self.warn(
                    Loss::Data,
                    path,
                    pick(
                        "Un relleno sólido tiene componentes incompletos.",
                        "A solid fill has incomplete components.",
                    )
                    .to_owned(),
                );
                continue;
            }
            if color.get("a").is_some() && number(color, "a").is_none() {
                self.warn(
                    Loss::Data,
                    path,
                    pick(
                        "El canal alfa del relleno no es numérico y se reemplazó por 1.",
                        "The alpha channel of the fill is not a number and was replaced with 1.",
                    )
                    .to_owned(),
                );
            }
            if ["r", "g", "b", "a"]
                .iter()
                .filter_map(|key| number(color, key))
                .any(|value| !(0.0..=1.0).contains(&value))
            {
                self.warn(
                    Loss::Data,
                    path,
                    pick(
                        "Los componentes de color fuera de 0–1 se limitaron al intervalo.",
                        "Color components outside 0–1 were limited to it.",
                    )
                    .to_owned(),
                );
            }
            let component = |key| number(color, key).unwrap_or(0.0).clamp(0.0, 1.0);
            if paint.get("opacity").is_some() && number(paint, "opacity").is_none() {
                self.warn(
                    Loss::Data,
                    path,
                    pick(
                        "La opacidad del relleno no es numérica y se reemplazó por 1.",
                        "The opacity of the fill is not a number and was replaced with 1.",
                    )
                    .to_owned(),
                );
            }
            let paint_opacity = match number(paint, "opacity") {
                Some(opacity) if opacity.is_finite() => {
                    if !(0.0..=1.0).contains(&opacity) {
                        self.warn(
                            Loss::Data,
                            path,
                            pick(
                                "La opacidad del relleno se limitó a 0–1.",
                                "The fill opacity was limited to 0–1.",
                            )
                            .to_owned(),
                        );
                    }
                    opacity.clamp(0.0, 1.0)
                }
                Some(_) => {
                    self.warn(
                        Loss::Data,
                        path,
                        pick(
                            "La opacidad inválida del relleno se reemplazó por 1.",
                            "The invalid opacity of the fill was replaced with 1.",
                        )
                        .to_owned(),
                    );
                    1.0
                }
                None => 1.0,
            };
            let alpha = number(color, "a").unwrap_or(1.0).clamp(0.0, 1.0);
            let color = Color {
                r: (component("r") * 255.0).round() as u8,
                g: (component("g") * 255.0).round() as u8,
                b: (component("b") * 255.0).round() as u8,
                a: (alpha * paint_opacity * 255.0).round() as u8,
            };
            return (Some(color), None);
        }
        (None, None)
    }

    fn warn(&mut self, kind: Loss, path: &str, detail: String) {
        if self.report.warnings.len() < MAX_WARNINGS {
            self.report.warnings.push(ImportWarning {
                kind,
                node: self.current,
                source_path: path.to_owned(),
                detail,
            });
        } else {
            self.report.omitted_warnings += 1;
        }
    }
}

/// Ends the id of the layer that holds a frame's picture.
const PICTURE_ID: &str = "#picture";

struct Picture {
    /// None if it is not available.
    asset: Option<designer_core::AssetId>,
    scale_mode: designer_core::ImageScaleMode,
    opacity: f64,
}

struct Outline {
    path: designer_core::PathData,
    /// Relative to the layer's corner.
    bounds: Rect,
    paint: OutlinePaint,
}

/// What an outline is painted with.
enum OutlinePaint {
    /// The layer's fill and stroke.
    Shape,
    /// Only its stroke.
    Line,
    /// Its stroke's color, as a fill.
    Stroke,
}

fn page_color(source: &Value) -> Color {
    let part = |key| {
        number(&source["backgroundColor"], key)
            .map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8)
    };
    match (part("r"), part("g"), part("b")) {
        (Some(r), Some(g), Some(b)) => Color::rgb(r, g, b),
        _ => Color::rgb(30, 31, 36),
    }
}

/// What a rotation leaves out of how a layer is seen.
enum Rest {
    None,
    /// It is mirrored before it turns.
    Mirror(Turn),
    /// It is not a rotation, or its size is not known: the layer is straight.
    Whole(Turn),
}

impl Rest {
    fn turn(self) -> Turn {
        match self {
            Self::None => Turn::NONE,
            Self::Mirror(turn) | Self::Whole(turn) => turn,
        }
    }
}

/// Degrees without the noise of the numbers of a matrix.
fn rounded(degrees: f64) -> f64 {
    // Adding zero takes the sign off a negative one.
    (degrees * 1e4).round() / 1e4 + 0.0
}

/// The rotation of a matrix, in degrees, and how it is mirrored before that.
/// Nothing if it also slants or resizes.
fn turned(turn: Turn) -> Option<(f64, Option<Turn>)> {
    let Turn { a, b, c, d } = turn;
    let off = [a.hypot(b) - 1.0, c.hypot(d) - 1.0, a * c + b * d];
    if off.iter().any(|off| off.abs() > 5e-3) {
        return None;
    }
    let angle = b.atan2(a).to_degrees();
    if a * d - b * c > 0.0 {
        return Some((rounded(angle), None));
    }
    // Upside down, or the other way around and half a turn: the one that
    // turns less.
    let mirror = |a, d| {
        Some(Turn {
            a,
            b: 0.0,
            c: 0.0,
            d,
        })
    };
    Some(if angle.abs() <= 90.0 {
        (rounded(angle), mirror(1.0, -1.0))
    } else {
        let angle = designer_core::turn::upright(angle + 180.0);
        (rounded(angle), mirror(-1.0, 1.0))
    })
}

/// What a layer measures before it turns, from the file or else from the
/// straight box around it. Near an eighth of a turn the box does not say.
fn own_size(source: &Value, around: Rect, angle: f64) -> Option<(f64, f64)> {
    let size = &source["size"];
    if let (Some(width), Some(height)) = (number(size, "x"), number(size, "y")) {
        return (width >= 0.0 && height >= 0.0).then_some((width, height));
    }
    let (width, height) = (around.width, around.height);
    if source["type"].as_str() == Some("LINE") {
        return Some((width.hypot(height), 0.0));
    }
    let (sin, cos) = angle.to_radians().sin_cos();
    let (sin, cos) = (sin.abs(), cos.abs());
    let apart = cos * cos - sin * sin;
    if apart.abs() < 0.05 {
        return None;
    }
    let own = (
        (width * cos - height * sin) / apart,
        (height * cos - width * sin) / apart,
    );
    (own.0 > -0.01 && own.1 > -0.01).then_some((own.0.max(0.0), own.1.max(0.0)))
}

/// Whether a layer is filled with a picture.
fn pictured(source: &Value) -> bool {
    source["fills"].as_array().is_some_and(|paints| {
        (paints.iter()).any(|paint| {
            paint["type"].as_str() == Some("IMAGE") && paint["visible"].as_bool() != Some(false)
        })
    })
}

/// How a layer is turned inside its frame.
fn own_turn(source: &Value) -> Turn {
    let cell = |row: usize, column: usize| source["relativeTransform"][row][column].as_f64();
    match (cell(0, 0), cell(1, 0), cell(0, 1), cell(1, 1)) {
        (Some(a), Some(b), Some(c), Some(d)) => {
            let turn = Turn { a, b, c, d };
            if turn.is_none() { Turn::NONE } else { turn }
        }
        _ => match number(source, "rotation") {
            Some(angle) if angle != 0.0 => Turn::rotation(angle),
            _ => Turn::NONE,
        },
    }
}

/// Width of a layer's stroke and the sides that have it.
fn stroke_sides(source: &Value) -> Option<(f64, designer_core::StrokeSides)> {
    let each = &source["individualStrokeWeights"];
    let side = |key| number(each, key);
    match (side("top"), side("right"), side("bottom"), side("left")) {
        (Some(top), Some(right), Some(bottom), Some(left)) => Some((
            top.max(right).max(bottom).max(left),
            designer_core::StrokeSides {
                top: top > 0.0,
                right: right > 0.0,
                bottom: bottom > 0.0,
                left: left > 0.0,
            },
        )),
        _ => Some((number(source, "strokeWeight")?, Default::default())),
    }
}

fn stroke_align(source: &Value) -> designer_core::StrokeAlign {
    match source["strokeAlign"].as_str() {
        Some("INSIDE") => designer_core::StrokeAlign::Inside,
        Some("OUTSIDE") => designer_core::StrokeAlign::Outside,
        _ => designer_core::StrokeAlign::Center,
    }
}

/// Fill and absolute settings of a child of an auto layout frame.
fn child_fill(
    layout: &mut designer_core::NodeLayout,
    direction: designer_core::LayoutDirection,
    source: &Value,
) {
    use designer_core::LayoutDirection;
    let grows = number(source, "layoutGrow").is_some_and(|g| g > 0.0);
    let stretches = source["layoutAlign"].as_str() == Some("STRETCH");
    let (main_fill, cross_fill) = (grows, stretches);
    match direction {
        LayoutDirection::Horizontal => {
            layout.fill_width = main_fill;
            layout.fill_height = cross_fill;
        }
        LayoutDirection::Vertical => {
            layout.fill_height = main_fill;
            layout.fill_width = cross_fill;
        }
    }
    // Newer files say it directly.
    if source["layoutSizingHorizontal"].as_str() == Some("FILL") {
        layout.fill_width = true;
    }
    if source["layoutSizingVertical"].as_str() == Some("FILL") {
        layout.fill_height = true;
    }
    if source["layoutPositioning"].as_str() == Some("ABSOLUTE") {
        layout.absolute = true;
        layout.fill_width = false;
        layout.fill_height = false;
    }
}

/// Figma's variant names read as "Property=Value, Property=Value".
fn variant_properties(name: &str) -> Option<std::collections::BTreeMap<String, String>> {
    let mut properties = std::collections::BTreeMap::new();
    for pair in name.split(',') {
        let (key, value) = pair.split_once('=')?;
        let (key, value) = (key.trim(), value.trim());
        if key.is_empty() || value.is_empty() {
            return None;
        }
        properties.insert(key.to_owned(), value.to_owned());
    }
    designer_core::components::valid_properties(&properties).then_some(properties)
}

/// The Figma id of the main component's layer an instance layer copies:
/// "I<instance>;<layer>" copies "<layer>", and "I<instance>;<inner>;<layer>",
/// in an instance that the main holds, copies "I<inner>;<layer>".
fn copied_source(figma_id: &str) -> Option<std::borrow::Cow<'_, str>> {
    let (_, layer) = figma_id.strip_prefix('I')?.split_once(';')?;
    Some(if layer.contains(';') {
        format!("I{layer}").into()
    } else {
        layer.into()
    })
}

impl ImportContext {
    fn auto_layout(&mut self, source: &Value, path: &str) -> Option<designer_core::AutoLayout> {
        use designer_core::{AutoLayout, LayoutAlign, LayoutDirection, LayoutJustify, Padding};
        let direction = match source["layoutMode"].as_str()? {
            "HORIZONTAL" => LayoutDirection::Horizontal,
            "VERTICAL" => LayoutDirection::Vertical,
            "GRID" => {
                self.warn(
                    Loss::Layout,
                    path,
                    pick(
                        "El auto layout en cuadrícula se importa con las posiciones fijas.",
                        "Grid auto layout is imported with fixed positions.",
                    )
                    .to_owned(),
                );
                return None;
            }
            _ => return None,
        };
        if source["layoutWrap"].as_str() == Some("WRAP") {
            self.warn(
                Loss::Layout,
                path,
                pick(
                    "El auto layout con ajuste de línea se importa con las posiciones fijas.",
                    "Auto layout with wrapping is imported with fixed positions.",
                )
                .to_owned(),
            );
            return None;
        }
        let spacing = |key: &str| {
            number(source, key)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0)
                .clamp(0.0, designer_core::layout::MAX_SPACING)
        };
        let gap = number(source, "itemSpacing")
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .clamp(
                -designer_core::layout::MAX_SPACING,
                designer_core::layout::MAX_SPACING,
            );
        let justify = match source["primaryAxisAlignItems"].as_str() {
            Some("CENTER") => LayoutJustify::Center,
            Some("MAX") => LayoutJustify::End,
            Some("SPACE_BETWEEN") => LayoutJustify::SpaceBetween,
            _ => LayoutJustify::Start,
        };
        let align = match source["counterAxisAlignItems"].as_str() {
            Some("CENTER") => LayoutAlign::Center,
            Some("MAX") => LayoutAlign::End,
            Some("BASELINE") => {
                self.warn(
                    Loss::Layout,
                    path,
                    pick(
                        "La alineación por línea base se importa como alineación al inicio.",
                        "Baseline alignment is imported as alignment to the start.",
                    )
                    .to_owned(),
                );
                LayoutAlign::Start
            }
            _ => LayoutAlign::Start,
        };
        let hug = |mode: Option<&str>, sizing: Option<&str>| {
            sizing == Some("HUG") || (sizing.is_none() && mode == Some("AUTO"))
        };
        let hug_main = hug(
            source["primaryAxisSizingMode"].as_str(),
            match direction {
                LayoutDirection::Horizontal => source["layoutSizingHorizontal"].as_str(),
                LayoutDirection::Vertical => source["layoutSizingVertical"].as_str(),
            },
        );
        let hug_cross = hug(
            source["counterAxisSizingMode"].as_str(),
            match direction {
                LayoutDirection::Horizontal => source["layoutSizingVertical"].as_str(),
                LayoutDirection::Vertical => source["layoutSizingHorizontal"].as_str(),
            },
        );
        let (hug_width, hug_height) = match direction {
            LayoutDirection::Horizontal => (hug_main, hug_cross),
            LayoutDirection::Vertical => (hug_cross, hug_main),
        };
        Some(AutoLayout {
            direction,
            gap,
            padding: Padding {
                top: spacing("paddingTop"),
                right: spacing("paddingRight"),
                bottom: spacing("paddingBottom"),
                left: spacing("paddingLeft"),
            },
            align,
            justify,
            hug_width,
            hug_height,
        })
    }

    fn constraints(&mut self, source: &Value, layout: &mut designer_core::NodeLayout) {
        use designer_core::{HorizontalConstraint as H, VerticalConstraint as V};
        let constraints = &source["constraints"];
        layout.horizontal = match constraints["horizontal"].as_str() {
            Some("RIGHT") => H::Right,
            Some("LEFT_RIGHT") => H::LeftRight,
            Some("CENTER") => H::Center,
            Some("SCALE") => H::Scale,
            _ => H::Left,
        };
        layout.vertical = match constraints["vertical"].as_str() {
            Some("BOTTOM") => V::Bottom,
            Some("TOP_BOTTOM") => V::TopBottom,
            Some("CENTER") => V::Center,
            Some("SCALE") => V::Scale,
            _ => V::Top,
        };
    }

    /// Link instances to their components and their layers to the layers
    /// they copy, recording what differs as overrides. Variant properties
    /// come from the names of components inside sets.
    fn resolve_components(&mut self, document: &mut Document) {
        use designer_core::ComponentRole;
        let by_figma: HashMap<String, NodeId> = self
            .report
            .id_map
            .iter()
            .map(|m| (m.source_id.clone(), m.node))
            .chain(self.added.iter().map(|(node, id)| (id.clone(), *node)))
            .collect();
        let figma_of: HashMap<NodeId, String> = self
            .report
            .id_map
            .iter()
            .map(|m| (m.node, m.source_id.clone()))
            .chain(self.added.iter().cloned())
            .collect();
        // Variant properties from names inside sets.
        for page in &mut document.pages {
            fn sets(nodes: &mut [SharedNode]) {
                for node in nodes {
                    if matches!(node.component, Some(ComponentRole::Set)) {
                        for child in &mut node.children {
                            let child = &mut **child;
                            if let (Some(ComponentRole::Main { properties }), Some(parsed)) =
                                (&mut child.component, variant_properties(&child.name))
                            {
                                *properties = parsed;
                            }
                        }
                    }
                    sets(&mut node.children);
                }
            }
            sets(&mut page.nodes);
        }
        // Mains by id, to compare instance layers against.
        let mut mains: HashMap<NodeId, SharedNode> = HashMap::new();
        for page in &document.pages {
            fn collect(nodes: &[SharedNode], out: &mut HashMap<NodeId, SharedNode>) {
                for node in nodes {
                    if matches!(node.component, Some(ComponentRole::Main { .. })) {
                        out.insert(node.id, node.clone());
                    }
                    collect(&node.children, out);
                }
            }
            collect(&page.nodes, &mut mains);
        }
        fn find(node: &Node, id: NodeId) -> Option<&Node> {
            if node.id == id {
                return Some(node);
            }
            node.children.iter().find_map(|c| find(c, id))
        }
        let instances = std::mem::take(&mut self.instances);
        // Layers of an instance follow its main, also those that are
        // instances themselves. The outer ones come first.
        let mut inside = HashSet::new();
        for (instance, component) in instances {
            if inside.contains(&instance) {
                continue;
            }
            let main = by_figma
                .get(&component)
                .copied()
                .filter(|id| mains.contains_key(id));
            let Some(page) = document
                .pages
                .iter_mut()
                .find(|p| p.node(instance).is_some())
            else {
                continue;
            };
            let Some(main) = main else {
                let name = page
                    .node(instance)
                    .map(|n| n.name.clone())
                    .unwrap_or_default();
                self.current = Some(instance);
                self.warn(Loss::Component,
                    &name,
                    pick("El componente de esta instancia no está en el archivo; se importó como marco.", "The component of this instance is not in the file; it was imported as a frame.").to_owned(),
                );
                continue;
            };
            let main_node = &mains[&main];
            // An instance inside its own main cannot be represented.
            if find(main_node, instance).is_some() {
                continue;
            }
            let node = page.node_mut(instance).expect("found above");
            let links = Links {
                figma_of: &figma_of,
                by_figma: &by_figma,
            };
            let overridden = links.link(node, main_node, None);
            node.component = Some(ComponentRole::Instance { main, overridden });
            fn mark(nodes: &[SharedNode], inside: &mut HashSet<NodeId>) {
                for node in nodes {
                    inside.insert(node.id);
                    mark(&node.children, inside);
                }
            }
            mark(&node.children, &mut inside);
        }
    }

    /// Create the local styles layers use, from the first layer using each,
    /// and link the layers.
    fn resolve_styles(&mut self, document: &mut Document, root: &Value) {
        use designer_core::{ColorStyle, StyleId, StyleSlot, TextStyleDef};
        let mut ids: HashMap<String, StyleId> = HashMap::new();
        let styled = std::mem::take(&mut self.styled);
        for (node_id, slot, figma) in styled {
            let name = root["styles"][&figma]["name"]
                .as_str()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or(&figma)
                .chars()
                .take(designer_core::styles::MAX_STYLE_NAME_CHARS)
                .collect::<String>();
            let Some(page) = document
                .pages
                .iter_mut()
                .find(|p| p.node(node_id).is_some())
            else {
                continue;
            };
            let node = page.node_mut(node_id).expect("found above");
            let id = match ids.get(&figma) {
                Some(id) => *id,
                None => {
                    let id = document.styles.next_id();
                    let created = match (slot, &node.kind) {
                        (StyleSlot::Text, NodeKind::Text { style, .. }) => {
                            document.styles.texts.insert(
                                id,
                                TextStyleDef {
                                    name,
                                    style: style.clone(),
                                },
                            );
                            true
                        }
                        (StyleSlot::Fill, _) if node.gradient.is_some() => false,
                        (StyleSlot::Fill, _) => node.fill.is_some_and(|color| {
                            document.styles.colors.insert(
                                id,
                                ColorStyle {
                                    name,
                                    color,
                                    gradient: None,
                                },
                            );
                            true
                        }),
                        (StyleSlot::Stroke, _) => node.stroke.is_some_and(|s| {
                            document.styles.colors.insert(
                                id,
                                ColorStyle {
                                    name,
                                    color: s.color,
                                    gradient: None,
                                },
                            );
                            true
                        }),
                        _ => false,
                    };
                    if !created {
                        continue;
                    }
                    ids.insert(figma, id);
                    id
                }
            };
            // A linked layer takes the value of the style, so it must have it.
            let color = document.styles.colors.get(&id).map(|style| style.color);
            let fits = match slot {
                StyleSlot::Text => document.styles.texts.get(&id).is_some_and(|def| {
                    matches!(&node.kind, NodeKind::Text { style, .. }
                    if *style == designer_core::TextStyle {
                        sizing: style.sizing,
                        ..def.style.clone()
                    })
                }),
                StyleSlot::Fill => color.is_some() && node.fill == color && node.gradient.is_none(),
                StyleSlot::Stroke => {
                    color.is_some() && node.stroke.map(|stroke| stroke.color) == color
                }
            };
            if fits {
                node.styles.set(slot, Some(id));
            }
        }
    }
}

/// Which source layer each imported layer is, to pair instances and mains.
struct Links<'a> {
    figma_of: &'a HashMap<NodeId, String>,
    by_figma: &'a HashMap<String, NodeId>,
}

impl Links<'_> {
    /// Whether a layer is the picture of the frame that holds it.
    fn is_picture(&self, layer: NodeId) -> bool {
        self.figma_of
            .get(&layer)
            .is_some_and(|id| id.ends_with(PICTURE_ID))
    }

    /// The layer of the main that a layer of an instance copies.
    fn source(&self, copy: NodeId) -> Option<NodeId> {
        let source = copied_source(self.figma_of.get(&copy)?)?;
        self.by_figma.get(source.as_ref()).copied()
    }

    /// Link the layers of `node` to those of `original`, which it copies,
    /// and return what `node` has of its own. `parent` is the frame that
    /// holds it inside the instance; the instance itself has none.
    fn link(
        &self,
        node: &mut Node,
        original: &Node,
        parent: Option<&designer_core::NodeLayout>,
    ) -> std::collections::BTreeSet<designer_core::Overridable> {
        use designer_core::{ComponentRole, Overridable};
        let mut own = std::collections::BTreeSet::new();
        let mut differs = |property, differs: bool| {
            if differs {
                own.insert(property);
            }
        };
        differs(
            Overridable::Fill,
            node.fill != original.fill || node.gradient != original.gradient,
        );
        differs(Overridable::Stroke, node.stroke != original.stroke);
        differs(Overridable::Effects, node.effects != original.effects);
        differs(Overridable::Opacity, node.opacity != original.opacity);
        differs(Overridable::Visible, node.visible != original.visible);
        match (&node.kind, &original.kind) {
            (
                NodeKind::Text { content, style },
                NodeKind::Text {
                    content: main_content,
                    style: main_style,
                },
            ) => {
                differs(Overridable::Text, content != main_content);
                differs(Overridable::TextStyle, style != main_style);
            }
            (kind, main) => differs(Overridable::Shape, kind != main),
        }
        match parent {
            // An instance always keeps its own place and size.
            None => differs(
                Overridable::Layout,
                node.layout.auto != original.layout.auto,
            ),
            Some(parent) => {
                differs(Overridable::Layout, node.layout != original.layout);
                // The layout places the layer again; only its size is its own.
                let placed = parent.auto.is_some() && node.visible && !node.layout.absolute;
                let far = |a: f64, b: f64| (a - b).abs() > 1e-3;
                let (a, b) = (node.bounds, original.bounds);
                differs(
                    Overridable::Bounds,
                    far(node.rotation, original.rotation)
                        || far(a.width, b.width)
                        || far(a.height, b.height)
                        || (!placed && (far(a.x, b.x) || far(a.y, b.y))),
                );
            }
        }
        let same_layers = node.children.len() == original.children.len()
            && node
                .children
                .iter()
                .zip(&original.children)
                .all(|(copy, main)| {
                    self.source(copy.id) == Some(main.id)
                        || (self.is_picture(copy.id) && self.is_picture(main.id))
                });
        if same_layers {
            let layout = node.layout;
            for (copy, main) in node.children.iter_mut().zip(&original.children) {
                let overridden = self.link(copy, main, Some(&layout));
                copy.component = Some(ComponentRole::Copy {
                    source: main.id,
                    overridden,
                });
            }
        } else {
            // Such as another icon in place of the main's: it stays as it is.
            fn unlink(nodes: &mut [SharedNode]) {
                for node in nodes {
                    node.component = None;
                    unlink(&mut node.children);
                }
            }
            unlink(&mut node.children);
            own.insert(Overridable::Children);
        }
        own
    }
}

fn limited_path(parent: &str, name: &str) -> String {
    const MAX_PATH_CHARS: usize = 1024;
    let path = format!("{parent}/{name}");
    if path.chars().count() <= MAX_PATH_CHARS {
        return path;
    }
    let mut shortened: String = path.chars().take(MAX_PATH_CHARS - 3).collect();
    shortened.push_str("...");
    shortened
}

fn string(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

fn number(value: &Value, key: &str) -> Option<f64> {
    value.get(key)?.as_f64()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warnings_say_what_is_lost_and_of_which_layer() {
        let mut root: Value = serde_json::from_str(SOURCE).unwrap();
        root["name"] = serde_json::json!("Shop");
        let node = &mut root["document"]["children"][0]["children"][0];
        node["relativeTransform"] = serde_json::json!([[1, 0.5, 0], [0, 1, 0]]);
        node["interactions"] = serde_json::json!([{"trigger": {"type": "ON_CLICK"}}]);
        let result = import_figma_json(root.to_string().as_bytes()).unwrap();
        assert_eq!(result.document.name, "Shop");
        let layer = result.document.pages[0].nodes[0].id;
        let mut lost: Vec<_> = (result.report.warnings.iter())
            .map(|warning| (warning.kind, warning.node))
            .collect();
        lost.sort();
        assert_eq!(
            lost,
            [
                (Loss::Rotation, Some(layer)),
                (Loss::Prototype, Some(layer))
            ]
        );
        assert_eq!(
            serde_json::to_value(&result.report.warnings[0]).unwrap()["node"],
            serde_json::json!(layer)
        );
    }

    const SOURCE: &str = r#"{
      "document": {
        "name": "Kit",
        "children": [{
          "id": "page:1",
          "name": "Main",
          "type": "CANVAS",
          "children": [{
            "id": "shape:1",
            "name": "Button",
            "type": "RECTANGLE",
            "absoluteBoundingBox": {"x": 20, "y": 30, "width": 120, "height": 40},
            "fills": [{"type": "SOLID", "color": {"r": 0.2, "g": 0.4, "b": 0.6}}]
          }]
        }]
      }
    }"#;

    #[test]
    fn imports_first_visible_solid_stroke_with_opacity() {
        let mut root: Value = serde_json::from_str(SOURCE).unwrap();
        let node = &mut root["document"]["children"][0]["children"][0];
        node["strokeWeight"] = serde_json::json!(3.0);
        node["strokes"] = serde_json::json!([
            {"type":"SOLID","visible":false,"color":{"r":1.0,"g":0.0,"b":0.0}},
            {"type":"GRADIENT_LINEAR"},
            {"type":"SOLID","opacity":0.5,"color":{"r":0.2,"g":0.4,"b":0.6,"a":0.5}}
        ]);
        let result = import_figma_json(root.to_string().as_bytes()).unwrap();
        assert_eq!(
            result.document.pages[0].nodes[0].stroke,
            Some(designer_core::Stroke {
                width: 3.0,
                color: Color {
                    r: 51,
                    g: 102,
                    b: 153,
                    a: 64
                },
                align: Default::default(),
                sides: Default::default(),
            })
        );
    }

    #[test]
    fn imports_shadows_and_blurs() {
        use designer_core::{Effect, EffectKind};
        let mut root: Value = serde_json::from_str(SOURCE).unwrap();
        let node = &mut root["document"]["children"][0]["children"][0];
        node["effects"] = serde_json::json!([
            {"type":"DROP_SHADOW","visible":true,"radius":12.0,"spread":-2.0,
             "offset":{"x":3.0,"y":5.0},"color":{"r":1.0,"g":0.0,"b":0.0,"a":0.5}},
            {"type":"INNER_SHADOW","visible":false,"radius":1.0},
            {"type":"FOREGROUND_BLUR","radius":4000.0},
            {"type":"BACKGROUND_BLUR","radius":7.0}
        ]);
        let result = import_figma_json(root.to_string().as_bytes()).unwrap();
        let effects = &result.document.pages[0].nodes[0].effects;
        assert_eq!(
            effects[0],
            Effect {
                kind: EffectKind::DropShadow,
                visible: true,
                blur: 12.0,
                color: Color {
                    r: 255,
                    g: 0,
                    b: 0,
                    a: 128
                },
                x: 3.0,
                y: 5.0,
                spread: -2.0,
            }
        );
        let rest: Vec<_> = effects[1..].iter().map(|e| (e.kind, e.blur)).collect();
        assert_eq!(
            rest,
            [
                (EffectKind::LayerBlur, 1000.0),
                (EffectKind::BackgroundBlur, 7.0)
            ]
        );
        assert!(result.report.warnings.is_empty());

        let node = &mut root["document"]["children"][0]["children"][0];
        node["effects"] = serde_json::json!([{"type":"NOISE","radius":1.0}]);
        let result = import_figma_json(root.to_string().as_bytes()).unwrap();
        assert!(result.document.pages[0].nodes[0].effects.is_empty());
        assert_eq!(result.report.warnings.len(), 1);
    }

    #[test]
    fn imports_supported_hierarchy_and_reports_identifier_mapping() {
        let result = import_figma_json(SOURCE.as_bytes()).expect("valid import");
        assert_eq!(result.document.name, "Kit");
        assert_eq!(result.document.pages[0].name, "Main");
        let node = &result.document.pages[0].nodes[0];
        assert_eq!(node.id, NodeId(1));
        assert_eq!(node.bounds, Rect::new(20.0, 30.0, 120.0, 40.0));
        assert_eq!(
            node.fill,
            Some(Color {
                r: 51,
                g: 102,
                b: 153,
                a: 255
            })
        );
        assert_eq!(result.report.id_map[0].source_id, "shape:1");
        assert_eq!(result.report.imported_nodes, 1);
        assert!(result.report.warnings.is_empty());
        assert!(result.document.validate().is_ok());
    }

    #[test]
    fn unsupported_geometry_is_preserved_as_a_reported_group() {
        let source = SOURCE.replace("RECTANGLE", "VECTOR");
        let result = import_figma_json(source.as_bytes()).expect("valid import");
        assert!(matches!(
            result.document.pages[0].nodes[0].kind,
            NodeKind::Group
        ));
        assert_eq!(result.report.warnings.len(), 1);
    }

    #[test]
    fn nested_bounds_are_relative_to_the_parent() {
        let mut root = serde_json::from_str::<Value>(SOURCE).expect("valid fixture");
        root["document"]["children"][0]["children"][0]["children"] = serde_json::json!([{
            "id": "shape:child",
            "name": "Icon",
            "type": "ELLIPSE",
            "absoluteBoundingBox": {"x": 25, "y": 40, "width": 10, "height": 10}
        }]);
        let result = import_figma_json(root.to_string().as_bytes()).expect("valid import");
        assert_eq!(
            result.document.pages[0].nodes[0].children[0].bounds,
            Rect::new(5.0, 10.0, 10.0, 10.0)
        );
    }

    /// Import a turned frame with another one that is turned inside it.
    fn turned_card(with_size: bool) -> ImportResult {
        let page = Placement::PAGE;
        let card = page.inside(Rect::new(100.0, 50.0, 200.0, 80.0), 20.0);
        let label = card.inside(Rect::new(10.0, 12.0, 90.0, 30.0), 10.0);
        let source = |id: &str, place: Placement, own: f64| {
            let around = place.around();
            let mut layer = serde_json::json!({
                "id": id, "type": "FRAME", "name": id, "rotation": own.to_radians(),
                "absoluteBoundingBox": {"x": around.x, "y": around.y,
                    "width": around.width, "height": around.height},
            });
            if with_size {
                layer["size"] = serde_json::json!({"x": place.area.width, "y": place.area.height});
            }
            layer
        };
        let mut root = source("1:1", card, 20.0);
        root["children"] = serde_json::json!([source("1:2", label, 10.0)]);
        let file = serde_json::json!({"document": {"children": [
            {"id": "0:1", "type": "CANVAS", "name": "Page", "children": [root]}]}});
        import_figma_json(file.to_string().as_bytes()).expect("valid import")
    }

    #[test]
    fn turned_layers_keep_their_angle_size_and_place() {
        for with_size in [true, false] {
            let result = turned_card(with_size);
            assert!(result.report.warnings.is_empty(), "{:?}", result.report);
            let card = &result.document.pages[0].nodes[0];
            let label = &card.children[0];
            assert_eq!((card.rotation, label.rotation), (20.0, 10.0));
            for (found, wanted) in [
                (card.bounds, Rect::new(100.0, 50.0, 200.0, 80.0)),
                (label.bounds, Rect::new(10.0, 12.0, 90.0, 30.0)),
            ] {
                let off = [
                    found.x - wanted.x,
                    found.y - wanted.y,
                    found.width - wanted.width,
                    found.height - wanted.height,
                ];
                assert!(off.iter().all(|off| off.abs() < 1e-3), "{found:?}");
            }
        }
    }

    #[test]
    fn a_mirrored_layer_is_not_taken_for_a_turned_one() {
        let turn = |a, b, c, d| turned(Turn { a, b, c, d });
        assert!(matches!(turn(-1.0, 0.0, 0.0, 1.0), Some((0.0, Some(_)))));
        assert!(matches!(turn(1.0, 0.0, 0.0, -1.0), Some((0.0, Some(_)))));
        assert!(matches!(turn(-1.0, 0.0, 0.0, -1.0), Some((180.0, None))));
        assert!(matches!(turn(0.0, 1.0, -1.0, 0.0), Some((90.0, None))));
        assert!(turn(1.0, 0.0, 0.5, 1.0).is_none());
        // Turned an eighth, the box around a layer does not say its size.
        let around = Rect::new(0.0, 0.0, 50.0, 50.0);
        assert!(own_size(&Value::Null, around, 45.0).is_none());
    }

    #[test]
    fn lossy_text_style_and_out_of_range_values_are_reported() {
        let mut root = serde_json::from_str::<Value>(SOURCE).expect("valid fixture");
        let node = &mut root["document"]["children"][0]["children"][0];
        node["type"] = Value::String("TEXT".to_owned());
        node["name"] = Value::String("N".repeat(MAX_NAME_CHARS + 5));
        node["characters"] = Value::String("x".repeat(MAX_TEXT_CHARS + 5));
        node["style"] = serde_json::json!({"fontFamily": "Example"});
        node["rotation"] = serde_json::json!(12);
        node["opacity"] = serde_json::json!(1.5);
        node["layoutMode"] = Value::String("HORIZONTAL".to_owned());
        node["strokes"] = serde_json::json!([{"type": "SOLID"}]);
        node["isMask"] = Value::Bool(true);
        node["fills"] = serde_json::json!([
            {"type": "SOLID", "color": {"r": 0.1}},
            {"type": "SOLID", "color": {"r": 0.2, "g": 0.3, "b": 0.4}}
        ]);
        let result = import_figma_json(root.to_string().as_bytes()).expect("valid import");
        let imported = &result.document.pages[0].nodes[0];
        assert_eq!(imported.name.chars().count(), MAX_NAME_CHARS);
        assert!(matches!(
            &imported.kind,
            NodeKind::Text { content, style } if content.chars().count() == MAX_TEXT_CHARS && style.family == "Example"
        ));
        assert_eq!(imported.opacity, 1.0);
        assert_eq!(
            imported.fill,
            Some(Color {
                r: 51,
                g: 77,
                b: 102,
                a: 255
            })
        );
        for expected in [
            "nombre se acortó",
            "texto se acortó",
            "inclinación",
            "opacidad se limitó",
            "grosor válido",
            "componentes incompletos",
            "Solo se importa",
            "máscaras",
            "recorte de contenido",
        ] {
            assert!(
                result
                    .report
                    .warnings
                    .iter()
                    .any(|warning| warning.detail.contains(expected)),
                "missing warning containing {expected:?}"
            );
        }
    }

    #[test]
    fn malformed_optional_values_are_reported_instead_of_silently_normalized() {
        let mut root = serde_json::from_str::<Value>(SOURCE).expect("valid fixture");
        let node = &mut root["document"]["children"][0]["children"][0];
        node["opacity"] = Value::String("opaque".to_owned());
        node["visible"] = Value::String("yes".to_owned());
        node["fills"] = serde_json::json!({"not": "an array"});
        node["children"] = Value::String("not an array".to_owned());
        let result = import_figma_json(root.to_string().as_bytes()).expect("valid import");
        let details: Vec<_> = result
            .report
            .warnings
            .iter()
            .map(|warning| warning.detail.as_str())
            .collect();
        assert!(
            details
                .iter()
                .any(|detail| detail.contains("no es numérica"))
        );
        assert!(
            details
                .iter()
                .any(|detail| detail.contains("no es booleano"))
        );
        assert!(
            details
                .iter()
                .any(|detail| detail.contains("lista de rellenos"))
        );
        assert!(details.iter().any(|detail| detail.contains("nodos hijos")));
    }

    #[test]
    fn malformed_fill_metadata_is_reported() {
        let mut root = serde_json::from_str::<Value>(SOURCE).expect("valid fixture");
        root["document"]["children"][0]["children"][0]["fills"] = serde_json::json!([{
            "type": "SOLID",
            "visible": "yes",
            "opacity": "half",
            "color": {"r": 0.1, "g": 0.2, "b": 0.3, "a": "opaque"}
        }]);
        let result = import_figma_json(root.to_string().as_bytes()).expect("valid import");
        let details: Vec<_> = result
            .report
            .warnings
            .iter()
            .map(|warning| warning.detail.as_str())
            .collect();
        assert!(details.iter().any(|detail| detail.contains("visibilidad")));
        assert!(details.iter().any(|detail| detail.contains("canal alfa")));
        assert!(
            details
                .iter()
                .any(|detail| detail.contains("opacidad del relleno"))
        );
    }

    #[test]
    fn warning_report_limit_counts_omitted_details() {
        let mut context = ImportContext {
            current: None,
            next_node: 1,
            report: ImportReport::default(),
            source_ids: HashSet::new(),
            instances: Vec::new(),
            styled: Vec::new(),
            pictures: Pictures::default(),
            added: Vec::new(),
            turn: Turn::NONE,
        };
        for index in 0..MAX_WARNINGS + 3 {
            context.warn(Loss::Data, "page/node", format!("warning {index}"));
        }
        assert_eq!(context.report.warnings.len(), MAX_WARNINGS);
        assert_eq!(context.report.omitted_warnings, 3);
    }

    #[test]
    fn malformed_sources_and_resource_limits_are_rejected() {
        assert!(matches!(
            import_figma_json(b"{}"),
            Err(ImportError::MissingDocument)
        ));
        assert!(matches!(
            import_figma_json(b"["),
            Err(ImportError::InvalidJson(_))
        ));
        assert!(matches!(
            import_figma_json(&vec![b' '; MAX_IMPORT_BYTES as usize + 1]),
            Err(ImportError::TooLarge("JSON"))
        ));
    }
}
