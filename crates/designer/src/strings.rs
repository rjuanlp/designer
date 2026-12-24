//! Interface text, in Spanish and English. All copy is original.

use designer_engine::preferences::PanelKind;
use std::{fmt::Display, path::Path};

use designer_core::NodeKind;
use designer_engine::{
    language::{Language, pick},
    say,
};

/// Application name, also used in the window title.
pub const APP_NAME: &str = designer_engine::identity::DISPLAY_NAME;

/// The ways of working on a page, chosen in the header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// Draw and edit layers, components and styles.
    Design,
    /// The same workspace with the timeline.
    Animate,
    /// Interactive states, tried on the canvas.
    Preview,
}

impl Screen {
    /// Every mode, in header order.
    pub const ALL: [Self; 3] = [Self::Design, Self::Animate, Self::Preview];

    /// Header label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Design => pick("Diseñar", "Design"),
            Self::Animate => pick("Animar", "Animate"),
            Self::Preview => pick("Prototipar", "Prototype"),
        }
    }

    /// The task that starts a document in this mode.
    pub fn task(self) -> &'static str {
        match self {
            Self::Design => pick("Diseñar una pantalla", "Design a screen"),
            Self::Animate => pick("Crear una animación", "Create an animation"),
            Self::Preview => pick("Hacer un prototipo", "Make a prototype"),
        }
    }

    /// Whether layers are drawn and edited on the canvas.
    pub fn edits(self) -> bool {
        self != Self::Preview
    }

    /// Position in [`Self::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }
}

/// A window that floats over the workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// Start a task or open a document.
    Documents,
    /// Import a file and review what is lost.
    Import,
    /// Appearance, shortcuts and system.
    Settings,
    /// Make pictures of the design.
    Export,
}

impl Dialog {
    /// Every window, for tests.
    #[cfg(test)]
    pub const ALL: [Self; 4] = [Self::Documents, Self::Import, Self::Settings, Self::Export];

    /// Window title.
    pub fn title(self) -> &'static str {
        match self {
            Self::Documents => pick("¿Qué quieres hacer?", "What do you want to do?"),
            Self::Import => pick("Importar", "Import"),
            Self::Settings => pick("Configuración", "Settings"),
            Self::Export => pick("Exportar", "Export"),
        }
    }
}

/// Sections of the settings window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    /// Light or dark, and the theme.
    Appearance,
    /// How the window is arranged, and the quick wheel.
    Space,
    /// The parts of the wheel, reached from the space.
    Wheel,
    /// Keyboard shortcuts.
    Shortcuts,
    /// Agents and graphics.
    System,
}

impl SettingsTab {
    /// Every section, in order.
    pub const ALL: [Self; 4] = [Self::Appearance, Self::Space, Self::Shortcuts, Self::System];

    /// Tab label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Appearance => pick("Apariencia", "Appearance"),
            Self::Space => pick("Espacio", "Space"),
            Self::Wheel => wheel(),
            Self::Shortcuts => pick("Atajos", "Shortcuts"),
            Self::System => pick("Sistema", "System"),
        }
    }
}

/// Name of a theme.
pub fn accent_label(accent: designer_engine::preferences::Accent) -> &'static str {
    use designer_engine::preferences::Accent;
    match accent {
        Accent::Plum => pick("Ciruela", "Plum"),
        Accent::Sea => pick("Mar", "Sea"),
        Accent::Raspberry => pick("Frambuesa", "Raspberry"),
        Accent::Cream => pick("Crema", "Cream"),
        Accent::Forest => pick("Bosque", "Forest"),
        Accent::Cobalt => pick("Cobalto", "Cobalt"),
        Accent::Midnight => pick("Medianoche", "Midnight"),
        Accent::Graphite => pick("Grafito", "Graphite"),
        Accent::Clay => pick("Arcilla", "Clay"),
        Accent::Lavender => pick("Lavanda", "Lavender"),
        Accent::Mint => pick("Menta", "Mint"),
        Accent::Lemon => pick("Limón", "Lemon"),
        Accent::Sky => pick("Cielo", "Sky"),
        Accent::Bubblegum => pick("Chicle", "Bubblegum"),
        Accent::Sunset => pick("Atardecer", "Sunset"),
        Accent::Wine => pick("Vino", "Wine"),
        Accent::Aurora => pick("Aurora", "Aurora"),
        Accent::Ink => pick("Tinta", "Ink"),
    }
}

pub fn open_documents() -> &'static str {
    pick("Documentos", "Documents")
}
pub fn open_import() -> &'static str {
    pick("Importar un archivo", "Import a file")
}
pub fn close_window() -> &'static str {
    pick("Cerrar", "Close")
}
pub fn file_menu() -> &'static str {
    pick("Guardar y ubicación", "Save and location")
}
pub fn your_documents() -> &'static str {
    pick("Tus documentos", "Your documents")
}
pub fn current_behind() -> &'static str {
    pick("Abierto detrás", "Open behind")
}
pub fn current_behind_unsaved() -> &'static str {
    pick("Abierto detrás. Sin guardar", "Open behind. Not saved")
}
pub fn file_missing() -> &'static str {
    pick("No se encuentra el archivo", "The file cannot be found")
}
pub fn file_unreadable() -> &'static str {
    pick("No se puede leer", "It cannot be read")
}
pub fn start_hint() -> &'static str {
    pick(
        "Elige una tarea o abre un documento",
        "Choose a task or open a document",
    )
}
/// Name of the frame a new task starts with.
pub fn first_frame() -> &'static str {
    pick("Pantalla", "Screen")
}
pub fn appearance_mode() -> &'static str {
    pick("Modo", "Mode")
}
pub fn theme_hint() -> &'static str {
    pick(
        "El logotipo, los fondos y los tres modos cambian con el tema.",
        "The logo, the backgrounds and the three modes change with the theme.",
    )
}
pub fn toolbar_handle() -> &'static str {
    pick(
        "Arrastra para mover la barra. Doble clic la devuelve abajo",
        "Drag to move the bar. Double-click puts it back at the bottom",
    )
}
pub fn interactions() -> &'static str {
    pick("Interacciones", "Interactions")
}
pub fn no_interactions() -> &'static str {
    pick(
        "Esta capa no tiene interacciones. Añade una con los botones de arriba.",
        "This layer has no interactions. Add one with the buttons above.",
    )
}
pub fn select_for_interaction() -> &'static str {
    pick(
        "Selecciona una capa para ver o crear sus interacciones.",
        "Select a layer to see or create its interactions.",
    )
}
pub fn try_interaction() -> &'static str {
    pick("Probar interacción", "Try the interaction")
}
pub fn transition_shorter() -> &'static str {
    pick("Acortar 50 ms", "50 ms shorter")
}
pub fn transition_longer() -> &'static str {
    pick("Alargar 50 ms", "50 ms longer")
}
pub fn transition_easing() -> &'static str {
    pick("Cambiar la curva", "Change the curve")
}
pub fn remove_change() -> &'static str {
    pick("Quitar este cambio", "Remove this change")
}
pub fn position_size() -> &'static str {
    pick("Posición y tamaño", "Position and size")
}
pub fn curve() -> &'static str {
    pick("Curva", "Curve")
}
pub fn resizing() -> &'static str {
    pick("Al redimensionar", "When resizing")
}
pub fn styles_component() -> &'static str {
    pick("Estilos y componente", "Styles and component")
}
pub fn change_easing() -> &'static str {
    pick("Cambiar el tipo de curva", "Change the kind of curve")
}
pub fn no_changes() -> &'static str {
    pick(
        "Este estado se ve igual que el diseño.",
        "This state looks the same as the design.",
    )
}
pub fn toggle_key() -> &'static str {
    pick(
        "Poner o quitar una clave en este momento",
        "Add or remove a key at this moment",
    )
}
pub fn no_fill_value() -> &'static str {
    pick("sin relleno", "no fill")
}

/// The hint under the documents while a project is open behind them.
pub fn back_to(name: &str) -> String {
    say!(
        "Toca el fondo para seguir con {name}",
        "Click the background to go on with {name}"
    )
}

/// Event of an interaction.
pub fn trigger_label(trigger: designer_core::PrototypeTrigger) -> &'static str {
    use designer_core::PrototypeTrigger;
    match trigger {
        PrototypeTrigger::Click => pick("Al pulsar", "On click"),
        PrototypeTrigger::Hover => pick("Al pasar", "On hover"),
        PrototypeTrigger::HoverLeave => pick("Al salir", "On leave"),
    }
}

/// Heading of the changes a prototype state makes.
pub fn changes_in(state: &str) -> String {
    say!("Cambia en «{state}»", "Changes in “{state}”")
}

/// The states an interaction joins.
pub fn from_to(from: &str, to: &str) -> String {
    format!("{from} → {to}")
}

/// Name of a language, in that language.
pub fn language_label(language: Language) -> &'static str {
    match language {
        Language::Spanish => "Español",
        Language::English => "English",
    }
}

/// Heading of the choice of language, in both, so that it can be found.
pub const LANGUAGE: &str = "Idioma / Language";

/// Name of a layer for an image file without a name.
pub fn image_name() -> &'static str {
    pick("Imagen", "Image")
}

/// Default name of a new text style.
pub fn new_text_style() -> &'static str {
    pick("Texto", "Text")
}

/// Default name of a nested sequence.
pub fn sequence_name(number: u64) -> String {
    say!("Secuencia {number}", "Sequence {number}")
}

/// Default name of the state an interaction leads to.
pub fn state_name(trigger: designer_core::PrototypeTrigger, number: u64) -> String {
    match trigger {
        designer_core::PrototypeTrigger::Hover => say!("Al pasar {number}", "On hover {number}"),
        _ => say!("Al pulsar {number}", "On click {number}"),
    }
}

/// Keys of a shortcut, as they are written on the keyboard.
pub fn keys(keys: &'static str) -> &'static str {
    match keys {
        "Mayús+A" => pick("Mayús+A", "Shift+A"),
        "Ctrl+Mayús+G" => pick("Ctrl+Mayús+G", "Ctrl+Shift+G"),
        "Supr" => pick("Supr", "Del"),
        same => same,
    }
}

/// How long ago a file was changed.
pub fn ago(elapsed: std::time::Duration) -> String {
    let minutes = elapsed.as_secs() / 60;
    let plural =
        |n: u64, one: &str, many: &str| format!("Hace {n} {}", if n == 1 { one } else { many });
    match minutes {
        0 => pick("Hace un momento", "Just now").to_owned(),
        1..60 => plural(
            minutes,
            pick("minuto", "minute"),
            pick("minutos", "minutes"),
        ),
        60..1440 => plural(minutes / 60, pick("hora", "hour"), pick("horas", "hours")),
        1440..43200 => plural(minutes / 1440, pick("día", "day"), pick("días", "days")),
        _ => plural(
            minutes / 43200,
            pick("mes", "month"),
            pick("meses", "months"),
        ),
    }
}

/// Canvas tools offered by the tool bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// Select and move.
    Move,
    /// Create a frame.
    Frame,
    /// Create a rectangle.
    Rectangle,
    /// Create an ellipse.
    Ellipse,
    /// Create a text layer.
    Text,
    /// Draw a Bézier path.
    Pen,
}

impl Tool {
    /// Every tool, in tool bar order.
    pub const ALL: [Self; 6] = [
        Self::Move,
        Self::Frame,
        Self::Rectangle,
        Self::Ellipse,
        Self::Text,
        Self::Pen,
    ];

    /// Tool bar label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Move => pick("Mover", "Move"),
            Self::Frame => pick("Marco", "Frame"),
            Self::Rectangle => pick("Rectángulo", "Rectangle"),
            Self::Ellipse => pick("Elipse", "Ellipse"),
            Self::Text => pick("Texto", "Text"),
            Self::Pen => pick("Pluma", "Pen"),
        }
    }
}

/// Panel shown in the narrow workspace layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NarrowPanel {
    /// Pages and layers.
    Layers,
    /// The canvas.
    Canvas,
    /// The inspector.
    Inspector,
}

impl NarrowPanel {
    /// Every panel, in switcher order.
    pub const ALL: [Self; 3] = [Self::Layers, Self::Canvas, Self::Inspector];

    /// Switcher label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Layers => pick("Capas", "Layers"),
            Self::Canvas => pick("Lienzo", "Canvas"),
            Self::Inspector => pick("Propiedades", "Properties"),
        }
    }
}

/// User-facing name of a node kind.
pub fn kind_label(kind: &NodeKind) -> &'static str {
    match kind {
        NodeKind::Frame { .. } => pick("Marco", "Frame"),
        NodeKind::Group => pick("Grupo", "Group"),
        NodeKind::Rectangle { .. } => pick("Rectángulo", "Rectangle"),
        NodeKind::Ellipse => pick("Elipse", "Ellipse"),
        NodeKind::Path { .. } => pick("Trazado", "Path"),
        NodeKind::Text { .. } => pick("Texto", "Text"),
        NodeKind::Image { .. } => pick("Imagen", "Image"),
    }
}

pub fn pages() -> &'static str {
    pick("Páginas", "Pages")
}
pub fn add_page() -> &'static str {
    pick("Añadir página", "Add page")
}
pub fn page_deleted() -> &'static str {
    pick(
        "Página eliminada. Ctrl+Z la recupera.",
        "Page deleted. Ctrl+Z brings it back.",
    )
}
pub fn move_page_up() -> &'static str {
    pick("Mover arriba", "Move up")
}
pub fn move_page_down() -> &'static str {
    pick("Mover abajo", "Move down")
}

/// Name of a copied page.
pub fn page_copy_name(name: &str) -> String {
    say!("{name} (copia)", "{name} (copy)")
}

/// Name given to a new page.
pub fn page_name(number: usize) -> String {
    say!("Página {number}", "Page {number}")
}
pub fn layers() -> &'static str {
    pick("Capas", "Layers")
}
pub fn locked() -> &'static str {
    pick("Bloqueada", "Locked")
}

/// Read by screen readers.
pub fn nothing_selected() -> &'static str {
    pick("Ninguna capa seleccionada", "No layer selected")
}
/// Heading of the properties while no layer is selected.
pub fn canvas() -> &'static str {
    pick("Lienzo", "Canvas")
}
pub fn canvas_color() -> &'static str {
    pick("Color del lienzo", "Canvas color")
}
/// Canvas colors offered beside the field.
pub fn canvas_colors() -> [(&'static str, [u8; 3]); 6] {
    [
        (pick("Blanco", "White"), [255, 255, 255]),
        (pick("Gris claro", "Light gray"), [245, 245, 245]),
        (pick("Gris", "Gray"), [229, 229, 229]),
        (pick("Gris oscuro", "Dark gray"), [68, 68, 68]),
        (pick("Carbón", "Charcoal"), [30, 31, 36]),
        (pick("Negro", "Black"), [0, 0, 0]),
    ]
}
pub fn name() -> &'static str {
    pick("Nombre", "Name")
}
pub fn kind() -> &'static str {
    pick("Tipo", "Type")
}
pub const POSITION_X: &str = "X";
pub const POSITION_Y: &str = "Y";
pub fn width() -> &'static str {
    pick("Ancho", "Width")
}
pub fn height() -> &'static str {
    pick("Alto", "Height")
}
pub fn radius() -> &'static str {
    pick("Radio", "Radius")
}
pub fn fill() -> &'static str {
    pick("Relleno", "Fill")
}
pub fn no_fill() -> &'static str {
    pick("Sin relleno", "No fill")
}
pub fn rotation() -> &'static str {
    pick("Giro", "Turn")
}
pub fn turn_left() -> &'static str {
    pick("Un cuarto de vuelta a la izquierda", "A quarter turn left")
}
pub fn turn_right() -> &'static str {
    pick("Un cuarto de vuelta a la derecha", "A quarter turn right")
}
/// An angle beside what turns.
pub fn degrees(angle: f64) -> String {
    format!("{}°", crate::inspector::number(angle))
}
pub fn opacity() -> &'static str {
    pick("Opacidad", "Opacity")
}
pub fn content() -> &'static str {
    pick("Contenido", "Content")
}
pub fn visible() -> &'static str {
    pick("Visible", "Visible")
}
pub fn yes() -> &'static str {
    pick("Sí", "Yes")
}
pub fn no() -> &'static str {
    pick("No", "No")
}

pub fn timeline() -> &'static str {
    pick("Línea de tiempo", "Timeline")
}
pub fn no_animations() -> &'static str {
    pick(
        "Aquí todavía no hay animaciones. Selecciona una capa para crear claves.",
        "Nothing is animated here yet. Select a layer to add keys.",
    )
}
pub fn play() -> &'static str {
    pick("Reproducir", "Play")
}
/// Stable playback announcement while the clock is running.
pub fn playing() -> &'static str {
    pick("Reproduciendo", "Playing")
}
pub fn pause() -> &'static str {
    pick("Pausar", "Pause")
}
pub fn time_back() -> &'static str {
    pick("Retroceder 100 ms", "Back 100 ms")
}
pub fn time_forward() -> &'static str {
    pick("Avanzar 100 ms", "Forward 100 ms")
}
pub fn duration() -> &'static str {
    pick("Duración", "Duration")
}
pub fn duration_less() -> &'static str {
    pick(
        "Acortar la duración 500 ms",
        "Shorten the duration by 500 ms",
    )
}
pub fn duration_more() -> &'static str {
    pick(
        "Alargar la duración 500 ms",
        "Extend the duration by 500 ms",
    )
}
pub fn add_key() -> &'static str {
    pick("Añadir clave", "Add key")
}
pub fn replace_key() -> &'static str {
    pick("Actualizar clave", "Update key")
}
pub fn remove_key() -> &'static str {
    pick("Quitar clave", "Remove key")
}
pub fn linear() -> &'static str {
    pick("Lineal", "Linear")
}
pub fn constant() -> &'static str {
    pick("Constante", "Constant")
}
pub fn ease_in() -> &'static str {
    curve_leave()
}
pub fn ease_out() -> &'static str {
    curve_arrive()
}
pub fn ease_in_out() -> &'static str {
    curve_soft()
}
pub fn ease_custom() -> &'static str {
    pick("Curva personalizada", "Custom curve")
}
pub fn animation_select() -> &'static str {
    pick(
        "Selecciona una capa para crear claves.",
        "Select a layer to create keys.",
    )
}
pub fn shape_between_keys() -> &'static str {
    pick(
        "Esta forma está animada: ve a una de sus claves, o crea una aquí, para cambiar sus puntos.",
        "This shape is animated: go to one of its keys, or make one here, to change its points.",
    )
}
/// What a layer does when its frame changes size.
pub fn resizing_told(
    h: designer_core::HorizontalConstraint,
    v: designer_core::VerticalConstraint,
) -> String {
    use designer_core::{HorizontalConstraint as H, VerticalConstraint as V};
    let across = match h {
        H::Left => pick("sigue pegada a la izquierda", "it stays by the left"),
        H::Right => pick("sigue pegada a la derecha", "it stays by the right"),
        H::LeftRight => pick("se estira a lo ancho", "it stretches across"),
        H::Center => pick("sigue centrada a lo ancho", "it stays centered across"),
        H::Scale => pick("se escala a lo ancho", "it scales across"),
    };
    let down = match v {
        V::Top => pick("pegada arriba", "by the top"),
        V::Bottom => pick("pegada abajo", "by the bottom"),
        V::TopBottom => pick("se estira a lo alto", "stretches down"),
        V::Center => pick("centrada a lo alto", "centered down"),
        V::Scale => pick("se escala a lo alto", "scales down"),
    };
    say!(
        "Si cambia el tamaño del marco, la capa {across} y {down}.",
        "When the frame changes size, {across} and {down}."
    )
}
pub fn zoom_handle() -> &'static str {
    pick(
        "Mover el zoom. Doble clic: a su esquina",
        "Move the zoom. Double-click: to its corner",
    )
}
pub fn back_to_initial() -> &'static str {
    pick("Volver a Inicial", "Back to Initial")
}
pub fn curves_back() -> &'static str {
    pick("Junto a la línea de tiempo", "Beside the timeline")
}
pub fn main_sequence() -> &'static str {
    pick("Principal", "Main")
}
pub fn add_sequence() -> &'static str {
    pick("Añadir secuencia", "Add sequence")
}
pub fn remove_sequence() -> &'static str {
    pick("Quitar secuencia", "Remove sequence")
}
pub fn prototype_states() -> &'static str {
    pick("Estados interactivos", "Interactive states")
}
pub fn create_hover_state() -> &'static str {
    pick("Crear estado al pasar", "Create a hover state")
}
pub fn create_click_state() -> &'static str {
    pick("Crear estado al pulsar", "Create a click state")
}
pub fn preview_initial() -> &'static str {
    pick("Inicial", "Initial")
}
pub fn preview_select_node() -> &'static str {
    pick(
        "Selecciona una capa en el panel para crear su interacción.",
        "Select a layer in the panel to create its interaction.",
    )
}
pub fn prototype_state_limit() -> &'static str {
    pick(
        "No se pueden crear más estados en esta página.",
        "No more states can be created on this page.",
    )
}
pub fn prototype_trigger_exists() -> &'static str {
    pick(
        "Esta capa ya tiene una interacción para ese disparador desde el estado inicial.",
        "This layer already has an interaction for that trigger from the initial state.",
    )
}
pub fn prototype_state_created() -> &'static str {
    pick(
        "Estás en el estado nuevo. Cambia este objeto, o cualquier otro, y se verá al activarlo.",
        "You are in the new state. Change this object, or any other, and it will show when triggered.",
    )
}
pub fn prototype_state_removed() -> &'static str {
    pick(
        "Se quitó el estado interactivo.",
        "The interactive state was removed.",
    )
}
pub fn remove_prototype_state() -> &'static str {
    pick("Quitar estado activo", "Remove the active state")
}
pub fn import_title() -> &'static str {
    pick("Importar", "Import")
}
pub fn import_pick_file() -> &'static str {
    pick("Elegir archivo de Figma", "Choose a Figma file")
}
pub fn import_other_file() -> &'static str {
    pick("Elegir otro archivo", "Choose another file")
}
pub fn import_apply() -> &'static str {
    pick("Abrir en Designer", "Open in Designer")
}
pub fn import_apply_key() -> &'static str {
    pick("Abrir en Designer (Intro)", "Open in Designer (Enter)")
}
pub fn import_no_result() -> &'static str {
    pick(
        "Elige un archivo .fig o JSON de Figma para empezar.",
        "Choose a Figma .fig or JSON file to start.",
    )
}
pub fn import_zone() -> &'static str {
    pick("Suelta aquí un archivo de Figma", "Drop a Figma file here")
}
pub fn import_zone_detail() -> &'static str {
    pick(
        "o haz clic para elegirlo · .fig o .json",
        "or click to choose it · .fig or .json",
    )
}
pub fn import_drop() -> &'static str {
    pick("Suelta para verlo", "Drop to see it")
}
pub fn import_drop_detail() -> &'static str {
    pick(
        "Todavía no se abre nada: primero lo revisas.",
        "Nothing opens yet: you look at it first.",
    )
}
pub fn import_opens_apart() -> &'static str {
    pick(
        "Se abre en una pestaña nueva. Tu archivo de Figma no cambia.",
        "It opens in a new tab. Your Figma file does not change.",
    )
}
pub fn import_empty_page() -> &'static str {
    pick("Página vacía", "Empty page")
}
pub fn import_fonts() -> &'static str {
    pick("Fuentes", "Fonts")
}
pub fn import_changes() -> &'static str {
    pick("Cambia al importar", "Changes on import")
}
pub fn import_nothing_lost() -> &'static str {
    pick(
        "Todo entra igual que en Figma.",
        "Everything comes in as in Figma.",
    )
}
pub fn fonts_looking() -> &'static str {
    pick("Buscando fuentes", "Looking for fonts")
}
pub fn all_fonts() -> &'static str {
    pick("Todas las fuentes", "All fonts")
}
pub fn change_font_instead() -> &'static str {
    pick("Cambiar el reemplazo", "Change the replacement")
}
pub fn close_notice() -> &'static str {
    pick("Cerrar aviso", "Close notice")
}

/// How to get a file out of Figma.
pub fn import_steps() -> [&'static str; 3] {
    [
        pick("En Figma, abre tu archivo", "In Figma, open your file"),
        pick("Archivo › Guardar copia local", "File › Save local copy"),
        pick("Suelta aquí el .fig", "Drop the .fig here"),
    ]
}

pub fn import_reading(name: &str) -> String {
    say!("Leyendo «{name}»…", "Reading “{name}”…")
}

pub fn import_failed(name: &str) -> String {
    say!("No se pudo leer «{name}»", "“{name}” could not be read")
}

/// Why a file cannot be imported, and what to do.
pub fn import_reason(error: &designer_engine::import::ImportError) -> String {
    use designer_engine::import::ImportError;
    let reason = match error {
        ImportError::Io(error) => {
            return say!(
                "Windows no deja leerlo: {error}",
                "Windows does not let it be read: {error}"
            );
        }
        ImportError::InvalidFig(reason) => &sentence(reason),
        ImportError::InvalidJson(_) | ImportError::MissingDocument => pick(
            "No es un archivo de Figma, o está incompleto.",
            "It is not a Figma file, or it is incomplete.",
        ),
        ImportError::NoPages => pick("No tiene páginas.", "It has no pages."),
        ImportError::TooLarge(_) => pick(
            "Es demasiado grande para importarlo de una vez.",
            "It is too large to import at once.",
        ),
        ImportError::InvalidDocument(_) => pick(
            "Tiene datos que no se pueden convertir.",
            "It has data that cannot be converted.",
        ),
    };
    say!(
        "{reason} En Figma, vuelve a guardar una copia local y suéltala aquí.",
        "{reason} In Figma, save a local copy again and drop it here."
    )
}

/// Some words as a sentence: with its capital and its full stop.
fn sentence(words: &str) -> String {
    let words = words.trim().trim_end_matches('.');
    let mut letters = words.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).chain(['.']).collect()
}

/// The numbers of a file and what each one counts.
pub fn import_count_names(
    pages: usize,
    layers: usize,
    pictures: usize,
) -> [(usize, &'static str); 3] {
    let name = |count, one, many| if count == 1 { one } else { many };
    [
        (
            pages,
            name(pages, pick("página", "page"), pick("páginas", "pages")),
        ),
        (
            layers,
            name(layers, pick("capa", "layer"), pick("capas", "layers")),
        ),
        (
            pictures,
            name(
                pictures,
                pick("imagen", "picture"),
                pick("imágenes", "pictures"),
            ),
        ),
    ]
}

pub fn import_counts(pages: usize, layers: usize, pictures: usize) -> String {
    import_count_names(pages, layers, pictures)
        .map(|(count, name)| format!("{count} {name}"))
        .join(", ")
}

/// What is lost of some layers, and how they end up.
pub fn import_loss(kind: designer_engine::import::Loss) -> (&'static str, &'static str) {
    use designer_engine::import::Loss;
    match kind {
        Loss::Rotation => (
            pick(
                "Capas reflejadas o inclinadas",
                "Mirrored or slanted layers",
            ),
            pick("quedan sin ese cambio", "stay without that change"),
        ),
        Loss::Prototype => (
            pick("Interacciones", "Interactions"),
            pick("no se traen", "are left out"),
        ),
        Loss::Picture => (
            pick("Imágenes", "Pictures"),
            pick("se ven distintas", "look different"),
        ),
        Loss::Shape => (
            pick("Trazos sin dibujo", "Shapes without outline"),
            pick("quedan vacíos", "stay empty"),
        ),
        Loss::Fill => (
            pick("Rellenos", "Fills"),
            pick("se simplifican", "are simplified"),
        ),
        Loss::Stroke => (
            pick("Bordes", "Strokes"),
            pick("se simplifican", "are simplified"),
        ),
        Loss::Effect => (
            pick("Efectos", "Effects"),
            pick("algunos se pierden", "some are lost"),
        ),
        Loss::Blend => (
            pick("Modos de fusión", "Blend modes"),
            pick("no se aplican", "are not applied"),
        ),
        Loss::Mask => (pick("Máscaras", "Masks"), pick("no recortan", "do not cut")),
        Loss::Corner => (
            pick("Esquinas distintas", "Uneven corners"),
            pick("se igualan", "become equal"),
        ),
        Loss::Text => (
            pick("Textos", "Texts"),
            pick("pierden algún estilo", "lose some style"),
        ),
        Loss::Layout => (
            pick("Auto layout", "Auto layout"),
            pick("queda más fijo", "is more fixed"),
        ),
        Loss::Component => (
            pick("Copias sueltas", "Loose instances"),
            pick("quedan como marcos", "become frames"),
        ),
        Loss::Data => (
            pick("Valores fuera de rango", "Values out of range"),
            pick("se ajustan", "are adjusted"),
        ),
    }
}

pub fn import_omitted(count: usize) -> String {
    say!(
        "Y {count} avisos más sin detalle.",
        "And {count} more without details."
    )
}

pub fn import_applied(nodes: usize, warnings: usize) -> String {
    say!(
        "Documento importado: {nodes} capas · {warnings} cambios",
        "Document imported: {nodes} layers · {warnings} changes"
    )
}

/// The size of a file.
pub fn file_size(bytes: u64) -> String {
    let (size, unit) = match bytes {
        0..1_000_000 => (bytes as f64 / 1e3, "KB"),
        _ => (bytes as f64 / 1e6, "MB"),
    };
    let size = if size < 10.0 {
        format!("{size:.1}")
    } else {
        format!("{size:.0}")
    };
    format!("{} {unit}", size.replace('.', pick(",", ".")))
}

/// What there is of a font.
pub(crate) fn font_state(state: crate::shell::FontState) -> &'static str {
    use crate::shell::FontState;
    match state {
        FontState::Here => pick("instalada", "installed"),
        FontState::Waiting => pick("buscando", "looking"),
        FontState::Found => pick("guardada", "kept"),
        FontState::Unknown => pick("no encontrada", "not found"),
        FontState::Failed => pick("no descargada", "not downloaded"),
    }
}

/// Why a font needs another one in its place.
pub(crate) fn font_missing(name: &str, state: crate::shell::FontState) -> String {
    if state == crate::shell::FontState::Failed {
        say!(
            "«{name}» no se pudo descargar. Elige con qué letra se ve.",
            "“{name}” could not be downloaded. Choose the font to see it with."
        )
    } else {
        say!(
            "«{name}» no está en los catálogos. Elige con qué letra se ve.",
            "“{name}” is not in the catalogs. Choose the font to see it with."
        )
    }
}

pub fn fonts_ready(ready: usize, all: usize) -> String {
    say!("{ready} de {all} listas", "{ready} of {all} ready")
}

pub fn count_of(done: usize, all: usize) -> String {
    say!("{done} de {all}", "{done} of {all}")
}

/// How many fonts were found for a document.
pub fn fonts_kept(count: usize) -> String {
    match count {
        0 => pick("Fuentes sin encontrar", "Fonts not found").to_owned(),
        1 => pick(
            "1 fuente guardada en el documento",
            "1 font kept in the document",
        )
        .to_owned(),
        count => say!(
            "{count} fuentes guardadas en el documento",
            "{count} fonts kept in the document"
        ),
    }
}

/// The fonts that were not found and what is seen in their place.
pub fn fonts_instead(names: &[(&str, Option<&str>)]) -> String {
    match names {
        [] => String::new(),
        [(name, Some(shown))] => {
            say!("{name} se ve con {shown}", "{name} is shown with {shown}")
        }
        [(name, None)] => say!(
            "{name} se ve con otra letra",
            "{name} is shown with another font"
        ),
        [(name, _), others @ ..] => {
            let more = others.len();
            say!(
                "{name} y {more} más se ven con otra letra",
                "{name} and {more} more are shown with another font"
            )
        }
    }
}

pub fn property_label(property: designer_core::Property) -> &'static str {
    use designer_core::Property;
    match property {
        Property::X => POSITION_X,
        Property::Y => POSITION_Y,
        Property::Width => width(),
        Property::Height => height(),
        Property::Opacity => opacity(),
        Property::Rotation => rotation(),
        Property::Radius => radius(),
    }
}

pub fn paint_label(part: designer_core::PaintPart) -> &'static str {
    use designer_core::PaintPart;
    match part {
        PaintPart::Fill => fill(),
        PaintPart::Stroke => stroke_color(),
        PaintPart::Effects => effects(),
    }
}

pub fn no_stroke_value() -> &'static str {
    pick("sin trazo", "no stroke")
}

/// What a state leaves in a layer, as one of its changes.
pub fn effects_told(count: usize) -> String {
    match count {
        0 => pick("Sin efectos", "No effects").into(),
        1 => pick("1 efecto", "1 effect").into(),
        n => say!("{n} efectos", "{n} effects"),
    }
}

pub fn route() -> &'static str {
    pick("Ruta", "Route")
}
pub fn route_hint() -> &'static str {
    pick(
        "Arrastra en el lienzo el punto del centro de la línea para curvarla",
        "Drag the point in the middle of the line on the canvas to bend it",
    )
}
pub fn route_faces() -> &'static str {
    pick(
        "Girar la capa hacia donde va",
        "Turn the layer to where it goes",
    )
}
pub fn route_straight() -> &'static str {
    pick("Volver a líneas rectas", "Back to straight lines")
}

pub fn milliseconds(time: u32) -> String {
    format!("{time} ms")
}
/// The total after the current time of an animation.
pub fn of_duration(duration: u32) -> String {
    format!("/ {duration} ms")
}
pub fn easing_label(easing: designer_core::Easing) -> &'static str {
    use designer_core::Easing;
    match easing {
        Easing::Constant => constant(),
        Easing::Linear => linear(),
        Easing::EaseIn => ease_in(),
        Easing::EaseOut => ease_out(),
        Easing::EaseInOut => ease_in_out(),
        Easing::CubicBezier { .. } => ease_custom(),
    }
}

pub fn undo() -> &'static str {
    pick("Deshacer", "Undo")
}
pub fn redo() -> &'static str {
    pick("Rehacer", "Redo")
}
pub fn delete_selection() -> &'static str {
    pick("Eliminar capa seleccionada", "Delete the selected layer")
}
pub fn save() -> &'static str {
    pick("Guardar", "Save")
}

pub fn canvas_preparing() -> &'static str {
    pick("Preparando el lienzo…", "Preparing the canvas…")
}
pub fn canvas_unavailable() -> &'static str {
    pick(
        "No se puede mostrar el lienzo",
        "The canvas cannot be shown",
    )
}

/// Name of a document that has no file yet.
pub fn untitled() -> &'static str {
    pick("Sin título", "Untitled")
}
pub fn save_as_keys() -> &'static str {
    pick("Ctrl+Mayús+S", "Ctrl+Shift+S")
}
pub fn export() -> &'static str {
    pick("Exportar…", "Export…")
}
pub fn export_keys() -> &'static str {
    pick("Ctrl+Mayús+E", "Ctrl+Shift+E")
}
pub fn export_folder() -> &'static str {
    pick("Exportar en esta carpeta", "Export to this folder")
}
pub fn export_preparing() -> &'static str {
    pick("Preparando la imagen…", "Preparing the picture…")
}
pub fn export_nothing() -> &'static str {
    pick(
        "No hay nada visible que exportar.",
        "There is nothing visible to export.",
    )
}
pub fn export_selection(count: usize) -> String {
    match count {
        1 => pick("La capa", "The layer").to_owned(),
        _ => say!("{count} capas", "{count} layers"),
    }
}
pub fn export_page() -> &'static str {
    pick("La página", "The page")
}
pub fn export_format() -> &'static str {
    pick("Formato", "Format")
}
pub fn export_sizes() -> &'static str {
    pick("Tamaños", "Sizes")
}
pub fn export_too_big() -> &'static str {
    pick(
        "Pasaría de 16.384 píxeles de lado",
        "It would pass 16,384 pixels on a side",
    )
}
pub fn export_texts() -> &'static str {
    pick("Textos", "Text")
}
pub fn export_outlines() -> &'static str {
    pick("Trazos", "Outlines")
}
pub fn export_editable() -> &'static str {
    pick("Editables", "Editable")
}
pub fn export_text_hint(editable: bool) -> &'static str {
    if editable {
        pick(
            "Se pueden corregir, pero necesitan la fuente instalada.",
            "They can be corrected, but need the font installed.",
        )
    } else {
        pick(
            "Se ven igual en cualquier programa.",
            "They look the same in every program.",
        )
    }
}
pub fn export_more(count: usize) -> String {
    say!("y {count} más", "and {count} more")
}
pub fn export_files(count: usize) -> String {
    match count {
        0 => pick("Elige al menos un tamaño", "Choose at least one size").to_owned(),
        1 => pick("Exportar 1 archivo", "Export 1 file").to_owned(),
        _ => say!("Exportar {count} archivos", "Export {count} files"),
    }
}
pub fn export_working() -> &'static str {
    pick("Exportando…", "Exporting…")
}
pub fn exported(count: usize, place: &std::path::Path) -> String {
    let name = place.file_name().unwrap_or(place.as_os_str());
    let place = name.display();
    match count {
        1 => say!("Exportado: {place}", "Exported: {place}"),
        _ => say!(
            "{count} archivos exportados en «{place}»",
            "{count} files exported to “{place}”"
        ),
    }
}
/// How the PDF is made.
pub fn pdf_paper() -> &'static str {
    pick("Hojas", "Sheets")
}
pub fn pdf_each() -> &'static str {
    pick("Una por marco", "One per frame")
}
pub fn pdf_one() -> &'static str {
    pick("Todo en una", "All in one")
}
pub fn pdf_no_frames() -> &'static str {
    pick("No hay marcos en la página", "The page has no frames")
}
pub fn pdf_sheets(count: usize) -> String {
    match count {
        1 => pick("1 hoja", "1 sheet").to_owned(),
        _ => say!("{count} hojas", "{count} sheets"),
    }
}
pub fn pdf_summary(count: usize) -> String {
    match count {
        0 => pick("Todas las hojas están fuera", "Every sheet is left out").to_owned(),
        1 => pick("1 hoja en 1 archivo", "1 sheet in 1 file").to_owned(),
        _ => say!("{count} hojas en 1 archivo", "{count} sheets in 1 file"),
    }
}
pub fn pdf_go(count: usize) -> String {
    match count {
        0 => pdf_summary(0),
        1 => pick("Exportar 1 hoja", "Export 1 sheet").to_owned(),
        _ => say!("Exportar {count} hojas", "Export {count} sheets"),
    }
}
pub fn pdf_making(at: usize, count: usize) -> String {
    say!("Hoja {at} de {count}", "Sheet {at} of {count}")
}
pub fn pdf_stop() -> &'static str {
    pick("Cancelar", "Cancel")
}
pub fn pdf_stopped() -> &'static str {
    pick(
        "Cancelado: no se guardó nada",
        "Cancelled: nothing was saved",
    )
}
pub fn pdf_open_folder() -> &'static str {
    pick("Abrir la carpeta", "Open the folder")
}
pub fn pdf_text() -> &'static str {
    pick("Texto", "Text")
}
pub fn pdf_text_hint(outlined: bool) -> &'static str {
    if outlined {
        pick(
            "Se ve igual, pero no se puede copiar.",
            "It looks the same, but cannot be copied.",
        )
    } else {
        pick(
            "Se puede seleccionar y buscar.",
            "It can be selected and searched.",
        )
    }
}
pub fn pdf_loose() -> &'static str {
    pick(
        "Lo suelto, en una hoja al final",
        "What is loose, in a last sheet",
    )
}
pub fn pdf_loose_hint(count: usize) -> String {
    match count {
        1 => pick("1 capa está fuera de los marcos", "1 layer is in no frame").to_owned(),
        _ => say!(
            "{count} capas están fuera de los marcos",
            "{count} layers are in no frame"
        ),
    }
}
pub fn pdf_loose_name() -> &'static str {
    pick("Lo suelto", "What is loose")
}
pub fn pdf_leave_out() -> &'static str {
    pick("Dejar fuera", "Leave out")
}
pub fn pdf_put_back() -> &'static str {
    pick("Volver a poner", "Put back")
}
pub fn pdf_see_all() -> &'static str {
    pick("Ver todas las hojas", "See every sheet")
}
pub fn pdf_see_one() -> &'static str {
    pick("Ver una hoja", "See one sheet")
}
pub fn export_failed(error: &dyn Display) -> String {
    say!(
        "No se pudo exportar. Detalle: {error}",
        "It could not be exported. Detail: {error}"
    )
}
/// What an SVG cannot have just as it is on the canvas.
pub fn export_picture() -> &'static str {
    pick("Imagen", "Picture")
}
pub fn export_animation() -> &'static str {
    pick("Animación", "Animation")
}
pub fn export_animation_go() -> &'static str {
    pick("Exportar animación", "Export animation")
}
pub fn film_format_hint(format: &str) -> &'static str {
    match format {
        "MP4" => pick("Vídeo para todo", "Video for anything"),
        "GIF" => pick("Chats y correo", "Chats and mail"),
        "APNG" => pick("Sin fondo", "See-through"),
        _ => pick("Fotogramas sueltos", "Single frames"),
    }
}
pub fn film_size() -> &'static str {
    pick("Tamaño", "Size")
}
pub fn film_rate() -> &'static str {
    pick("Fotogramas por segundo", "Frames per second")
}
pub fn film_quality() -> &'static str {
    pick("Calidad", "Quality")
}
pub fn film_light() -> &'static str {
    pick("Ligera", "Light")
}
pub fn film_best() -> &'static str {
    pick("Máxima", "Best")
}
pub fn film_lossless() -> &'static str {
    pick("Sin pérdida", "Lossless")
}
pub fn film_clear() -> &'static str {
    pick("Sin fondo", "No background")
}
pub fn film_endless() -> &'static str {
    pick("Repetir sin fin", "Repeat for ever")
}
pub fn film_cancelled() -> &'static str {
    pick("Exportación cancelada", "Export cancelled")
}
pub fn film_folder(name: &str) -> String {
    say!("{name}, carpeta de fotogramas", "{name}, folder of frames")
}
pub fn film_frame(done: u32, total: u32) -> String {
    say!("Fotograma {done} de {total}", "Frame {done} of {total}")
}
pub fn film_files(count: u32) -> String {
    match count {
        1 => pick("1 archivo", "1 file").to_owned(),
        _ => say!("{count} archivos", "{count} files"),
    }
}
/// A length of time, with the decimals it needs.
pub fn seconds(time_ms: u32) -> String {
    let time = f64::from(time_ms) / 1000.0;
    let time = if time_ms.is_multiple_of(100) {
        format!("{time:.1}")
    } else {
        format!("{time:.2}")
    };
    format!("{} s", time.replace('.', pick(",", ".")))
}
pub fn export_note(note: &designer_render::export::Note) -> String {
    use designer_render::export::Note;
    match note {
        Note::NeedsFonts(fonts) => {
            let fonts = fonts.join(", ");
            say!(
                "Necesita estas fuentes: {fonts}",
                "It needs these fonts: {fonts}"
            )
        }
        Note::ColoredLetters => pick(
            "Los emojis se quedan como texto y cada programa usa los suyos.",
            "Emoji stay as text, and each program uses its own.",
        )
        .to_owned(),
        Note::PictureGradient => pick(
            "Los degradados angulares y libres van como imagen: SVG no los tiene.",
            "Angular and free gradients are pictures: SVG has none.",
        )
        .to_owned(),
        Note::Filters => pick(
            "Sombras y desenfoques van como filtros; algún programa los dibuja distinto.",
            "Shadows and blurs are filters; some programs draw them differently.",
        )
        .to_owned(),
        Note::SoftPictures => pick(
            "Sombras y desenfoques van como imagen; lo demás, como formas y letras.",
            "Shadows and blurs are pictures; everything else is shapes and letters.",
        )
        .to_owned(),
    }
}
pub fn not_saved_yet() -> &'static str {
    pick(
        "Todavía no se ha guardado en un archivo.",
        "It has not been saved to a file yet.",
    )
}
pub fn new_document() -> &'static str {
    pick("Nuevo documento", "New document")
}
pub fn open_document() -> &'static str {
    pick("Abrir un archivo .dsg…", "Open a .dsg file…")
}
pub fn save_as() -> &'static str {
    pick("Guardar como…", "Save as…")
}
pub fn no_recent_documents() -> &'static str {
    pick(
        "Todavía no hay documentos recientes.",
        "There are no recent documents yet.",
    )
}
pub fn save_changes_title(name: &str) -> String {
    say!(
        "¿Guardar los cambios de «{name}»?",
        "Save the changes in “{name}”?"
    )
}
pub fn save_changes_detail() -> &'static str {
    pick(
        "Si no los guardas, se perderán al cerrar esta pestaña. Los demás proyectos siguen abiertos.",
        "If you do not save them, they will be lost when this tab closes. The other projects stay open.",
    )
}
/// The same question when the window closes with all its projects.
pub fn save_before_closing_detail() -> &'static str {
    pick(
        "Si no los guardas, se perderán al cerrar la ventana.",
        "If you do not save them, they will be lost when the window closes.",
    )
}
/// Ends the tooltip of a project's tab.
pub fn unsaved_mark() -> &'static str {
    pick(" · sin guardar", " · not saved")
}
pub fn open_projects() -> &'static str {
    pick("Proyectos abiertos", "Open projects")
}
pub fn open_projects_hint() -> &'static str {
    pick(
        "Dónde se ve la barra para cambiar de proyecto",
        "Where the bar to change project is",
    )
}
pub fn bar_side() -> &'static str {
    pick("Lateral", "Side")
}
pub fn bar_top() -> &'static str {
    pick("Arriba", "Top")
}
pub fn new_project() -> &'static str {
    pick("Proyecto nuevo (Ctrl+N)", "New project (Ctrl+N)")
}
pub fn close_project() -> &'static str {
    pick("Cerrar", "Close")
}
pub fn close_named(name: &str) -> String {
    say!("Cerrar {name}", "Close {name}")
}
/// Note under a recent document that has a tab.
pub fn already_open() -> &'static str {
    pick("Abierto", "Open")
}
pub fn discard() -> &'static str {
    pick("Descartar cambios", "Discard changes")
}
pub fn cancel() -> &'static str {
    pick("Cancelar", "Cancel")
}
pub fn recovery_title() -> &'static str {
    pick("Hay una sesión recuperable", "A session can be recovered")
}
pub fn recover() -> &'static str {
    pick("Recuperar", "Recover")
}
pub fn recovery_discard() -> &'static str {
    pick("Descartar recuperación", "Discard the recovery")
}
pub fn recovery_keep() -> &'static str {
    pick("Dejar intacta", "Leave it as it is")
}

/// A file is told by its name and folder: a whole path may not fit.
pub fn recovery_detail(name: &str, path: Option<&Path>) -> String {
    let file = path.and_then(|path| Some(path.file_stem()?.to_string_lossy()));
    let folder = path.and_then(|path| Some(path.parent()?.file_name()?.to_string_lossy()));
    let name = file.as_deref().unwrap_or(name);
    match folder {
        Some(folder) => say!(
            "Se encontró una copia sin guardar de «{name}», de la carpeta «{folder}».",
            "There is an unsaved copy of “{name}”, from the folder “{folder}”."
        ),
        None => say!(
            "Se encontró una copia sin guardar de «{name}».",
            "There is an unsaved copy of “{name}”."
        ),
    }
}

pub fn recovery_invalid(detail: &dyn Display) -> String {
    say!(
        "No se pudo validar una copia de recuperación. No se borrará sin tu decisión. Detalle: {detail}",
        "A recovery copy could not be checked. It will not be deleted unless you decide so. Detail: {detail}"
    )
}

pub fn recovery_failed(detail: &dyn Display) -> String {
    say!(
        "No se pudo completar la recuperación. Detalle: {detail}",
        "The recovery could not be completed. Detail: {detail}"
    )
}

pub fn recovery_save_failed(detail: &dyn Display) -> String {
    say!(
        "No se pudo guardar la copia de recuperación. Detalle: {detail}",
        "The recovery copy could not be saved. Detail: {detail}"
    )
}

pub fn preferences_save_failed(detail: &dyn Display) -> String {
    say!(
        "No se pudieron guardar las preferencias. Detalle: {detail}",
        "The preferences could not be saved. Detail: {detail}"
    )
}

/// Status after a successful save.
pub fn saved(path: Option<&Path>) -> String {
    match path {
        Some(path) => say!("Guardado en {}", "Saved in {}", path.display()),
        None => pick("Guardado", "Saved").to_owned(),
    }
}

/// Status after a failed save. The technical reason is kept in English.
pub fn save_failed(error: &designer_engine::dsg::DsgError) -> String {
    if matches!(error, designer_engine::dsg::DsgError::Locked { .. }) {
        return document_locked().to_owned();
    }
    say!(
        "No se pudo guardar; el archivo anterior no ha cambiado. Detalle: {error}",
        "It could not be saved; the previous file has not changed. Detail: {error}"
    )
}

/// Status after a file could not be opened.
pub fn open_failed(path: &Path, error: &designer_engine::dsg::DsgError) -> String {
    if matches!(error, designer_engine::dsg::DsgError::Locked { .. }) {
        return document_locked().to_owned();
    }
    say!(
        "No se pudo abrir {}. Detalle: {error}",
        "{} could not be opened. Detail: {error}",
        path.display()
    )
}

/// Status after a change was rejected by the document model.
pub fn change_failed(error: &dyn Display) -> String {
    say!(
        "No se pudo aplicar el cambio. Detalle: {error}",
        "The change could not be made. Detail: {error}"
    )
}

/// Status after the system file dialog failed.
pub fn dialog_failed(error: &dyn Display) -> String {
    say!(
        "No se pudo mostrar el diálogo de archivos. Detalle: {error}",
        "The file dialog could not be shown. Detail: {error}"
    )
}
pub fn open_sample() -> &'static str {
    pick("Abrir el documento de ejemplo", "Open the sample document")
}

pub fn theme() -> &'static str {
    pick("Tema", "Theme")
}
pub fn theme_dark() -> &'static str {
    pick("Oscuro", "Dark")
}
pub fn theme_light() -> &'static str {
    pick("Claro", "Light")
}
pub fn graphics() -> &'static str {
    pick("Gráficos", "Graphics")
}
pub fn graphics_adapter() -> &'static str {
    pick("Adaptador", "Adapter")
}
pub fn graphics_unavailable() -> &'static str {
    pick("No disponible", "Not available")
}
pub fn agents() -> &'static str {
    pick("Agentes", "Agents")
}
pub fn agent_pipe() -> &'static str {
    pick("Pipe de la sesión abierta", "Pipe of the open session")
}
pub fn agent_connect() -> &'static str {
    pick(
        "Conectar al documento abierto",
        "Connect to the open document",
    )
}
pub fn agent_open() -> &'static str {
    pick("Abrir una sesión independiente", "Open a separate session")
}
pub const AGENT_CONNECT_COMMAND: &str = "designer-mcp --connect";
pub const AGENT_OPEN_COMMAND: &str = "designer-mcp --open <archivo.dsg>";
pub fn mcp_updated() -> &'static str {
    pick(
        "El documento se actualizó desde un cliente MCP.",
        "The document was updated from an MCP client.",
    )
}

pub fn mcp_taken() -> &'static str {
    pick(
        "Otra ventana de Designer usa la conexión con asistentes (MCP); esta no los atiende.",
        "Another Designer window uses the connection with assistants (MCP); this one does not serve them.",
    )
}

/// Heading of the workspaces in the documents window.
pub fn your_workspaces() -> &'static str {
    pick("Tus workspaces", "Your workspaces")
}
pub fn workspaces_hint() -> &'static str {
    pick(
        "Cada ventana, con sus proyectos y su orden. Se guardan solos.",
        "Each window, with its projects and their order. They are saved by themselves.",
    )
}
pub fn new_workspace() -> &'static str {
    pick("Workspace nuevo", "New workspace")
}
pub fn new_window_keys() -> &'static str {
    pick("Ctrl+Mayús+N", "Ctrl+Shift+N")
}
pub fn unnamed_workspace() -> &'static str {
    pick("Sin nombre", "No name")
}
pub fn project_count(count: usize) -> String {
    match count {
        1 => pick("1 proyecto", "1 project").to_owned(),
        _ => say!("{count} proyectos", "{count} projects"),
    }
}
pub fn in_this_window() -> &'static str {
    pick("En esta ventana", "In this window")
}
pub fn in_another_window() -> &'static str {
    pick("En otra ventana", "In another window")
}
pub fn rename_workspace() -> &'static str {
    pick("Cambiar el nombre", "Rename")
}
pub fn forget_workspace() -> &'static str {
    pick(
        "Quitar de la lista. No borra ningún archivo",
        "Take off the list. No file is deleted",
    )
}
pub fn all_workspaces() -> &'static str {
    pick("Ver todos", "Show all")
}
pub fn fewer_workspaces() -> &'static str {
    pick("Ver menos", "Show fewer")
}
pub fn workspace_missing() -> &'static str {
    pick(
        "No se pudo abrir ningún archivo de ese workspace. Sigue en la lista.",
        "No file of that workspace could be opened. It is still in the list.",
    )
}
pub fn move_to_new_window() -> &'static str {
    pick("Mover a ventana nueva", "Move to a new window")
}
pub fn move_to_window(name: &str) -> String {
    say!("Mover a «{name}»", "Move to “{name}”")
}
pub fn workspaces_load_failed(error: &impl std::fmt::Display) -> String {
    say!(
        "No se pudo leer la lista de workspaces. Los archivos no se han tocado. Detalle: {error}",
        "The list of workspaces could not be read. The files were not touched. Detail: {error}"
    )
}
pub fn workspaces_save_failed(error: &impl std::fmt::Display) -> String {
    say!(
        "No se pudo guardar la lista de workspaces. Detalle: {error}",
        "The list of workspaces could not be saved. Detail: {error}"
    )
}

pub fn preferences_load_failed(error: &impl std::fmt::Display) -> String {
    say!(
        "No se pudieron leer las preferencias guardadas; se usan los valores predeterminados. Detalle: {error}",
        "The saved preferences could not be read; the default ones are used. Detail: {error}"
    )
}

/// Keyboard shortcuts by group.
pub fn shortcut_groups() -> [(&'static str, Vec<(&'static str, &'static str)>); 2] {
    [
        (
            pick("Archivo y edición", "File and editing"),
            vec![
                (pick("Guardar", "Save"), "Ctrl+S"),
                (
                    pick("Guardar como", "Save as"),
                    pick("Ctrl+Mayús+S", "Ctrl+Shift+S"),
                ),
                (pick("Exportar", "Export"), export_keys()),
                (pick("Abrir un archivo", "Open a file"), "Ctrl+O"),
                (pick("Nuevo documento", "New document"), "Ctrl+N"),
                (pick("Ventana nueva", "New window"), new_window_keys()),
                (pick("Siguiente proyecto", "Next project"), "Ctrl+Tab"),
                (
                    pick("Proyecto anterior", "Previous project"),
                    pick("Ctrl+Mayús+Tab", "Ctrl+Shift+Tab"),
                ),
                (
                    pick("Cerrar el proyecto", "Close the project"),
                    "Ctrl+W / Ctrl+F4",
                ),
                (pick("Deshacer", "Undo"), "Ctrl+Z"),
                (pick("Rehacer", "Redo"), "Ctrl+Y"),
                (pick("Seleccionar todo", "Select all"), "Ctrl+A"),
                (
                    pick("Sumar a la selección", "Add to the selection"),
                    pick("Mayús+clic", "Shift+click"),
                ),
                (
                    pick(
                        "Elegir uno a uno, también en grupos",
                        "Pick one by one, also in groups",
                    ),
                    pick("Ctrl+clic", "Ctrl+click"),
                ),
                (
                    pick("Copiar, cortar y pegar", "Copy, cut and paste"),
                    "Ctrl+C / X / V",
                ),
                (pick("Duplicar", "Duplicate"), "Ctrl+D"),
                (
                    pick(
                        "Mantener proporción o eje al arrastrar",
                        "Keep proportions or axis while dragging",
                    ),
                    pick("Mayús", "Shift"),
                ),
                (
                    pick(
                        "Cambiar el tamaño desde el centro",
                        "Resize from the center",
                    ),
                    "Alt",
                ),
                (
                    pick("Arrastrar sin alinear", "Drag without lining up"),
                    "Ctrl",
                ),
                (pick("Agrupar", "Group"), "Ctrl+G"),
                (
                    pick("Desagrupar", "Ungroup"),
                    pick("Ctrl+Mayús+G", "Ctrl+Shift+G"),
                ),
                (pick("Cambiar nombre", "Rename"), "F2"),
                (
                    pick("Borrar lo seleccionado", "Delete the selection"),
                    pick("Supr", "Del"),
                ),
                (
                    pick("Insertar imagen", "Insert image"),
                    pick("Ctrl+Mayús+K", "Ctrl+Shift+K"),
                ),
                (pick("Crear componente", "Create component"), "Ctrl+Alt+K"),
                ("Auto layout", pick("Mayús+A", "Shift+A")),
                (pick("Cancelar o cerrar", "Cancel or close"), "Esc"),
            ],
        ),
        (
            pick("Vista y teclado", "View and keyboard"),
            vec![
                (pick("Ajustar al contenido", "Fit content"), "Ctrl+0"),
                (pick("Zoom al 100 %", "Zoom to 100%"), "Ctrl+1"),
                (pick("Acercar", "Zoom in"), "Ctrl++"),
                (pick("Alejar", "Zoom out"), "Ctrl+-"),
                (
                    pick("Cambiar el zoom", "Change the zoom"),
                    pick("Ctrl+rueda", "Ctrl+wheel"),
                ),
                (
                    pick("Desplazar el lienzo", "Move the canvas"),
                    pick("Espacio+arrastre", "Space+drag"),
                ),
                (
                    pick("Reproducir la animación", "Play the animation"),
                    pick("Espacio", "Space"),
                ),
                (pick("Diseñar o animar", "Design or animate"), "Ctrl+T"),
                (
                    pick("Tema claro u oscuro", "Light or dark theme"),
                    pick("Ctrl+Mayús+L", "Ctrl+Shift+L"),
                ),
                (pick("Mover el foco", "Move the focus"), "Tab"),
                (
                    pick("Activar el control", "Activate the control"),
                    pick("Intro", "Enter"),
                ),
                (
                    pick("Recorrer una lista", "Go through a list"),
                    pick("Flechas", "Arrows"),
                ),
                (
                    pick("Contraer o ampliar capas", "Collapse or expand layers"),
                    "← →",
                ),
            ],
        ),
    ]
}

/// Accessibility navigation group.
pub fn sections() -> &'static str {
    pick("Secciones", "Sections")
}
/// Accessibility toolbar group.
pub fn tools_actions() -> &'static str {
    pick("Herramientas y acciones", "Tools and actions")
}

/// Document lock error.
pub fn document_locked() -> &'static str {
    pick(
        "Otro proceso tiene abierto este documento. Cierra esa sesión antes de abrirlo o guardarlo.",
        "Another process has this document open. Close that session before opening or saving it.",
    )
}

/// A distance on the canvas, with one decimal at most.
pub fn measure(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    rounded.to_string().replace('.', pick(",", "."))
}

/// A size on the canvas.
pub fn size(width: f64, height: f64) -> String {
    format!("{} × {}", measure(width), measure(height))
}

/// Inspector validation feedback.
pub fn invalid_property() -> &'static str {
    pick(
        "Valor no válido. Se ha restaurado el valor anterior.",
        "Not a valid value. The previous one is back.",
    )
}
pub fn clips_content() -> &'static str {
    pick("Recortar contenido", "Clip content")
}
pub fn reset_override() -> &'static str {
    pick("Restablecer propiedad", "Reset property")
}
pub fn add_fill() -> &'static str {
    pick("Añadir relleno", "Add fill")
}
pub fn hide_layer() -> &'static str {
    pick("Ocultar capa", "Hide layer")
}
pub fn show_layer() -> &'static str {
    pick("Mostrar capa", "Show layer")
}
pub fn lock_layer() -> &'static str {
    pick("Bloquear capa", "Lock layer")
}
pub fn unlock_layer() -> &'static str {
    pick("Desbloquear capa", "Unlock layer")
}
pub fn fold_layer() -> &'static str {
    pick("Contraer", "Collapse")
}
pub fn unfold_layer() -> &'static str {
    pick("Ampliar", "Expand")
}
pub fn fold_all() -> &'static str {
    pick("Contraer todas", "Collapse all")
}
pub fn unfold_all() -> &'static str {
    pick("Ampliar todas", "Expand all")
}
pub fn select_all() -> &'static str {
    pick("Seleccionar todo", "Select all")
}
pub fn rename() -> &'static str {
    pick("Cambiar nombre", "Rename")
}
pub fn duplicate() -> &'static str {
    pick("Duplicar", "Duplicate")
}
pub fn copy() -> &'static str {
    pick("Copiar", "Copy")
}
pub fn cut() -> &'static str {
    pick("Cortar", "Cut")
}
pub fn paste() -> &'static str {
    pick("Pegar", "Paste")
}
/// The layer of a picture that comes from the clipboard.
pub fn pasted_image() -> &'static str {
    pick("Imagen pegada", "Pasted image")
}
pub fn paste_image_failed(error: &impl std::fmt::Display) -> String {
    say!(
        "No se pudo pegar la imagen: {error}",
        "The image could not be pasted: {error}"
    )
}
pub fn nothing_to_paste() -> &'static str {
    pick(
        "No hay capas ni imágenes copiadas para pegar",
        "There are no copied layers or images to paste",
    )
}
pub fn group() -> &'static str {
    pick("Agrupar", "Group")
}
pub fn ungroup() -> &'static str {
    pick("Desagrupar", "Ungroup")
}
/// Name of a new group.
pub fn group_name() -> &'static str {
    pick("Grupo", "Group")
}
pub fn to_front() -> &'static str {
    pick("Traer al frente", "Bring to front")
}
pub fn raise() -> &'static str {
    pick("Subir", "Bring forward")
}
pub fn lower() -> &'static str {
    pick("Bajar", "Send backward")
}
pub fn to_back() -> &'static str {
    pick("Enviar al fondo", "Send to back")
}
pub fn show() -> &'static str {
    pick("Mostrar", "Show")
}
pub fn hide() -> &'static str {
    pick("Ocultar", "Hide")
}
pub fn lock() -> &'static str {
    pick("Bloquear", "Lock")
}
pub fn unlock() -> &'static str {
    pick("Desbloquear", "Unlock")
}
pub fn make_component() -> &'static str {
    pick("Crear componente", "Create component")
}
pub fn menu_add_auto_layout() -> &'static str {
    pick("Añadir auto layout", "Add auto layout")
}
pub fn menu_remove_auto_layout() -> &'static str {
    pick("Quitar auto layout", "Remove auto layout")
}
pub fn delete() -> &'static str {
    pick("Eliminar", "Delete")
}
/// What is being dragged in the tree when it is more than one layer.
pub fn layers_moving(count: usize) -> String {
    say!("{count} capas", "{count} layers")
}
/// Value of a property that differs between the selected layers.
pub fn mixed() -> &'static str {
    pick("Varios", "Mixed")
}
pub fn layers_selected(count: usize) -> String {
    say!("{count} capas seleccionadas", "{count} layers selected")
}
pub fn raise_layer() -> &'static str {
    pick("Subir capa", "Bring layer forward")
}
pub fn lower_layer() -> &'static str {
    pick("Bajar capa", "Send layer backward")
}

pub fn zoom_in() -> &'static str {
    pick("Acercar", "Zoom in")
}
pub fn zoom_out() -> &'static str {
    pick("Alejar", "Zoom out")
}
pub fn zoom_fit() -> &'static str {
    pick("Ajustar al contenido", "Fit content")
}
pub fn zoom_reset() -> &'static str {
    pick("Zoom al 100 %", "Zoom to 100%")
}

/// The zoom as a whole percentage, or a dash before the first frame.
pub fn zoom_percent(zoom: Option<f64>) -> String {
    match zoom {
        Some(zoom) if zoom < 0.01 => say!("{:.1} %", "{:.1}%", zoom * 100.0),
        Some(zoom) => say!("{} %", "{}%", (zoom * 100.0).round()),
        None => "—".to_owned(),
    }
}

pub fn stroke_color() -> &'static str {
    pick("Trazo", "Stroke")
}
pub fn stroke_width() -> &'static str {
    pick("Grosor", "Thickness")
}
pub fn add_stroke() -> &'static str {
    pick("A\u{00f1}adir trazo", "Add stroke")
}
pub fn remove_stroke() -> &'static str {
    pick("Quitar trazo", "Remove stroke")
}
pub fn effects() -> &'static str {
    pick("Efectos", "Effects")
}
pub fn add_effect() -> &'static str {
    pick("A\u{00f1}adir efecto", "Add effect")
}
pub fn remove_effect() -> &'static str {
    pick("Quitar efecto", "Remove effect")
}
pub fn hide_effect() -> &'static str {
    pick("Ocultar efecto", "Hide effect")
}
pub fn show_effect() -> &'static str {
    pick("Mostrar efecto", "Show effect")
}
pub fn effect_blur() -> &'static str {
    pick("Desenfoque", "Blur")
}
pub fn effect_spread() -> &'static str {
    pick("Extensi\u{00f3}n", "Spread")
}
/// The icon and name of a kind of effect.
pub fn effect_kind(kind: designer_core::EffectKind) -> (crate::icons::Icon, &'static str) {
    use crate::icons::Icon;
    use designer_core::EffectKind;
    match kind {
        EffectKind::DropShadow => (Icon::DropShadow, pick("Sombra", "Drop shadow")),
        EffectKind::InnerShadow => (Icon::InnerShadow, pick("Sombra interior", "Inner shadow")),
        EffectKind::LayerBlur => (Icon::LayerBlur, pick("Desenfocar la capa", "Layer blur")),
        EffectKind::BackgroundBlur => (
            Icon::BackgroundBlur,
            pick("Desenfocar lo de detr\u{00e1}s", "Background blur"),
        ),
    }
}
pub fn convert_path() -> &'static str {
    pick("Convertir en trazado", "Convert to path")
}

pub fn text_color() -> &'static str {
    pick("Color", "Color")
}
pub fn font_family() -> &'static str {
    pick("Fuente", "Font")
}
pub fn font_size() -> &'static str {
    pick("Tamaño", "Size")
}
pub fn font_weight() -> &'static str {
    pick("Peso", "Weight")
}
pub fn italic() -> &'static str {
    pick("Cursiva", "Italic")
}
pub fn line_height() -> &'static str {
    pick("Interlineado", "Line height")
}
pub fn letter_spacing() -> &'static str {
    pick("Espaciado", "Spacing")
}
pub fn text_align() -> &'static str {
    pick("Alineación", "Alignment")
}
pub fn text_box() -> &'static str {
    pick("Cuadro", "Box")
}
pub fn image_scale() -> &'static str {
    pick("Ajuste", "Scaling")
}
pub fn font_not_installed() -> &'static str {
    pick(
        "No instalada: se usa una fuente parecida",
        "Not installed: a similar font is used",
    )
}

/// Tooltip and accessible name of an inspector choice.
pub(crate) fn choice_label(choice: crate::inspector::Choice) -> &'static str {
    use crate::inspector::Choice;
    use crate::inspector::SizeMode;
    use designer_core::{
        HorizontalConstraint, ImageScaleMode, LayoutAlign, LayoutDirection, LayoutJustify,
        TextAlign, TextSizing, VerticalConstraint,
    };
    match choice {
        Choice::Align(TextAlign::Left) => pick("Alinear a la izquierda", "Align left"),
        Choice::Align(TextAlign::Center) => pick("Centrar", "Center"),
        Choice::Align(TextAlign::Right) => pick("Alinear a la derecha", "Align right"),
        Choice::Align(TextAlign::Justify) => pick("Justificar", "Justify"),
        Choice::Sizing(TextSizing::AutoWidth) => pick("Ancho automático", "Automatic width"),
        Choice::Sizing(TextSizing::AutoHeight) => pick("Alto automático", "Automatic height"),
        Choice::Sizing(TextSizing::Fixed) => pick("Tamaño fijo", "Fixed size"),
        Choice::Scale(ImageScaleMode::Fill) => pick("Rellenar", "Fill"),
        Choice::Scale(ImageScaleMode::Fit) => pick("Ajustar", "Fit"),
        Choice::Scale(ImageScaleMode::Stretch) => pick("Estirar", "Stretch"),
        Choice::Direction(LayoutDirection::Horizontal) => pick("Fila", "Row"),
        Choice::Direction(LayoutDirection::Vertical) => pick("Columna", "Column"),
        Choice::CrossAlign(LayoutAlign::Start) | Choice::Justify(LayoutJustify::Start) => {
            pick("Inicio", "Start")
        }
        Choice::CrossAlign(LayoutAlign::Center) | Choice::Justify(LayoutJustify::Center) => {
            pick("Centro", "Center")
        }
        Choice::CrossAlign(LayoutAlign::End) | Choice::Justify(LayoutJustify::End) => {
            pick("Final", "End")
        }
        Choice::Justify(LayoutJustify::SpaceBetween) => pick("Repartir", "Spread"),
        Choice::Width(SizeMode::Fixed) | Choice::Height(SizeMode::Fixed) => pick("Fijo", "Fixed"),
        Choice::Width(SizeMode::Hug) | Choice::Height(SizeMode::Hug) => pick("Ajustar", "Fit"),
        Choice::Width(SizeMode::Fill) | Choice::Height(SizeMode::Fill) => pick("Rellenar", "Fill"),
        Choice::Absolute(false) => pick("En el flujo", "In the flow"),
        Choice::Absolute(true) => pick("Absoluta", "Absolute"),
        Choice::Horizontal(HorizontalConstraint::Left) => pick("Izquierda", "Left"),
        Choice::Horizontal(HorizontalConstraint::Right) => pick("Derecha", "Right"),
        Choice::Horizontal(HorizontalConstraint::LeftRight)
        | Choice::Vertical(VerticalConstraint::TopBottom) => pick("Ambos", "Both"),
        Choice::Horizontal(HorizontalConstraint::Center)
        | Choice::Vertical(VerticalConstraint::Center) => pick("Centro", "Center"),
        Choice::Horizontal(HorizontalConstraint::Scale)
        | Choice::Vertical(VerticalConstraint::Scale) => pick("Escalar", "Scale"),
        Choice::Vertical(VerticalConstraint::Top) => pick("Arriba", "Top"),
        Choice::Vertical(VerticalConstraint::Bottom) => pick("Abajo", "Bottom"),
    }
}

/// Accessible name of a choice: the group it belongs to and its value,
/// since values such as pick("Centro", "Center") repeat across groups.
pub(crate) fn choice_accessible_label(choice: crate::inspector::Choice) -> String {
    use crate::inspector::Choice;
    let group = match choice {
        Choice::Align(_) | Choice::Sizing(_) | Choice::Scale(_) => {
            return choice_label(choice).into();
        }
        Choice::Direction(_) => layout_direction(),
        Choice::CrossAlign(_) => layout_align(),
        Choice::Justify(_) => layout_justify(),
        Choice::Width(_) => layout_width(),
        Choice::Height(_) => layout_height(),
        Choice::Absolute(_) => layout_position(),
        Choice::Horizontal(_) => pick("Restricción horizontal", "Horizontal constraint"),
        Choice::Vertical(_) => pick("Restricción vertical", "Vertical constraint"),
    };
    format!("{group}: {}", choice_label(choice))
}

pub fn component() -> &'static str {
    pick("Componente", "Component")
}
pub fn create_component() -> &'static str {
    pick(
        "Crear componente (Ctrl+Alt+K)",
        "Create component (Ctrl+Alt+K)",
    )
}
pub fn main_component() -> &'static str {
    pick("Principal", "Main")
}
pub fn component_set() -> &'static str {
    pick("Conjunto de variantes", "Variant set")
}
pub fn insert_instance() -> &'static str {
    pick("Insertar instancia", "Insert instance")
}
pub fn add_variant() -> &'static str {
    pick("Añadir variante", "Add variant")
}
pub fn go_to_main() -> &'static str {
    pick("Ir al componente principal", "Go to the main component")
}
pub fn reset_overrides() -> &'static str {
    pick("Restablecer cambios", "Reset changes")
}
pub fn detach_instance() -> &'static str {
    pick("Separar instancia", "Detach instance")
}
pub fn inside_instance() -> &'static str {
    pick("Parte de una instancia", "Part of an instance")
}
pub fn main_missing() -> &'static str {
    pick("Principal no encontrado", "Main component not found")
}
pub fn variants() -> &'static str {
    pick("Propiedades", "Properties")
}

pub fn library_no_components() -> &'static str {
    pick(
        "Un componente es una pieza que repites, como un botón: al cambiar el original cambian sus copias.",
        "A component is a piece that you repeat, such as a button: when the original changes, so do its copies.",
    )
}
pub fn library_no_colors() -> &'static str {
    pick(
        "Guarda un color desde la paleta: al cambiarlo aquí, cambia en todas las capas que lo usan.",
        "Save a color from the palette: changing it here changes it in every layer that uses it.",
    )
}
pub fn library_no_texts() -> &'static str {
    pick(
        "Guarda la fuente y el tamaño de un texto para que varios los compartan.",
        "Save the font and size of a text so that several can share them.",
    )
}
pub fn library_missing() -> &'static str {
    pick("Dependencias perdidas", "Missing components")
}
pub fn library_missing_hint() -> &'static str {
    pick(
        "Estas instancias siguen a un componente que ya no existe; conservan su último contenido.",
        "These instances follow a component that no longer exists; they keep their last content.",
    )
}
pub fn library_overrides() -> &'static str {
    pick("Instancias con cambios", "Instances with changes")
}
pub fn go_to_layer() -> &'static str {
    pick("Mostrar en el lienzo", "Show on the canvas")
}
pub fn update_text_style() -> &'static str {
    pick(
        "Tomar el estilo del texto seleccionado",
        "Take the style of the selected text",
    )
}
pub fn fill_style() -> &'static str {
    pick("Color guardado", "Saved color")
}
pub fn stroke_style() -> &'static str {
    pick("Trazo guardado", "Saved stroke")
}
pub fn text_style() -> &'static str {
    pick("Texto guardado", "Saved text")
}
pub fn create_style() -> &'static str {
    pick(
        "Guardar para usarlo en otras capas",
        "Save it to use it in other layers",
    )
}
pub fn unlink_style() -> &'static str {
    pick("Dejar de seguirlo", "Stop following it")
}
pub fn open_palette() -> &'static str {
    pick("Abrir la paleta", "Open the palette")
}
pub fn page_colors() -> &'static str {
    pick("Colores de la página", "Colors on the page")
}
pub fn saved_colors() -> &'static str {
    pick("Colores guardados", "Saved colors")
}
pub fn save_color() -> &'static str {
    pick("Guardar este color", "Save this color")
}
pub fn color_opacity() -> &'static str {
    pick("Opacidad del color", "Color opacity")
}
pub fn fill_solid() -> &'static str {
    pick("Color liso", "Solid color")
}
pub fn gradient_add() -> &'static str {
    pick("Añadir un color", "Add a color")
}
pub fn gradient_add_here() -> &'static str {
    pick(
        "Pulsa para añadir un color; arrastra los que hay para moverlos",
        "Click to add a color; drag the ones there to move them",
    )
}
pub fn gradient_remove() -> &'static str {
    pick("Quitar este color", "Remove this color")
}
pub fn gradient_angle() -> &'static str {
    pick(
        "Girar el degradado (Mayús: de 15 en 15 grados)",
        "Turn the gradient (Shift: in steps of 15 degrees)",
    )
}
pub fn arrange() -> &'static str {
    pick("Alinear y repartir", "Align and distribute")
}
pub fn arrange_gap() -> &'static str {
    pick("Separación", "Gap")
}
pub fn arrange_gap_hint() -> &'static str {
    pick(
        "Espacio entre las capas de una fila o columna",
        "Space between the layers of a row or column",
    )
}
pub fn align_left() -> &'static str {
    pick("Alinear a la izquierda", "Align left")
}
pub fn align_center_x() -> &'static str {
    pick("Centrar en horizontal", "Center horizontally")
}
pub fn align_right() -> &'static str {
    pick("Alinear a la derecha", "Align right")
}
pub fn align_top() -> &'static str {
    pick("Alinear arriba", "Align top")
}
pub fn align_center_y() -> &'static str {
    pick("Centrar en vertical", "Center vertically")
}
pub fn align_bottom() -> &'static str {
    pick("Alinear abajo", "Align bottom")
}
pub fn line_up_row() -> &'static str {
    pick("Poner en fila, centradas", "Put in a row, centered")
}
pub fn line_up_column() -> &'static str {
    pick("Poner en columna, centradas", "Put in a column, centered")
}
pub fn spread_x() -> &'static str {
    pick(
        "Repartir a lo ancho con el mismo espacio",
        "Distribute across with equal space",
    )
}
pub fn spread_y() -> &'static str {
    pick(
        "Repartir a lo alto con el mismo espacio",
        "Distribute down with equal space",
    )
}
pub fn font_layer_gone() -> &'static str {
    pick("el texto ya no existe", "the text no longer exists")
}

/// The name of a kind of gradient.
pub fn gradient_name(kind: designer_core::GradientKind) -> &'static str {
    use designer_core::GradientKind;
    match kind {
        GradientKind::Linear => pick("Degradado lineal", "Linear gradient"),
        GradientKind::Radial => pick("Degradado radial", "Radial gradient"),
        GradientKind::Angular => pick("Degradado angular", "Angular gradient"),
        GradientKind::Free => pick("Degradado personalizado", "Custom gradient"),
    }
}

/// Which color of a gradient is being edited.
pub fn gradient_color(number: usize, count: usize) -> String {
    say!("Color {number} de {count}", "Color {number} of {count}")
}

/// A component's page and how many instances use it.
pub fn library_place(page: &str, instances: usize) -> String {
    match instances {
        1 => say!("{page} · 1 instancia", "{page} · 1 instance"),
        n => say!("{page} · {n} instancias", "{page} · {n} instances"),
    }
}

/// How many layers use a style.
pub fn style_usage(layers: usize) -> String {
    match layers {
        0 => pick("Sin uso", "Not used").to_owned(),
        1 => pick("1 capa", "1 layer").to_owned(),
        n => say!("{n} capas", "{n} layers"),
    }
}

/// How many properties an instance overrides.
pub fn override_count(count: usize) -> String {
    match count {
        1 => pick("1 cambio", "1 change").to_owned(),
        n => say!("{n} cambios", "{n} changes"),
    }
}

/// Default name of a new style.
pub fn new_style_name(kind: &str, number: usize) -> String {
    format!("{kind} {number}")
}

/// Which main component an instance follows.
pub fn instance_of(main: &str) -> String {
    say!("Instancia de «{main}»", "Instance of “{main}”")
}

pub fn keep_proportions() -> &'static str {
    pick(
        "Mantener la proporción (Mayús lo invierte)",
        "Keep proportions (Shift does the opposite)",
    )
}
pub fn auto_layout() -> &'static str {
    pick("Auto layout", "Auto layout")
}
pub fn add_auto_layout() -> &'static str {
    pick("Añadir auto layout (Mayús+A)", "Add auto layout (Shift+A)")
}
pub fn remove_auto_layout() -> &'static str {
    pick(
        "Quitar auto layout (Mayús+A)",
        "Remove auto layout (Shift+A)",
    )
}
pub fn layout_direction() -> &'static str {
    pick("Dirección", "Direction")
}
pub fn layout_align() -> &'static str {
    pick("Alinear", "Align")
}
pub fn layout_justify() -> &'static str {
    pick("Distribuir", "Distribute")
}
pub fn layout_width() -> &'static str {
    pick("Ancho", "Width")
}
pub fn layout_height() -> &'static str {
    pick("Alto", "Height")
}
pub fn layout_position() -> &'static str {
    pick("Posición", "Position")
}
pub fn constraint_h() -> &'static str {
    pick("A lo ancho", "Across")
}
pub fn constraint_v() -> &'static str {
    pick("A lo alto", "Down")
}
pub fn gap() -> &'static str {
    pick("Espacio", "Gap")
}
pub fn padding() -> &'static str {
    pick("Margen int.", "Padding")
}

pub fn font_catalog() -> &'static str {
    pick(
        "Buscar fuentes (equipo, Google Fonts y Fontsource)",
        "Search fonts (this computer, Google Fonts and Fontsource)",
    )
}
pub fn fonts_local() -> &'static str {
    pick("En este equipo", "On this computer")
}
pub const GOOGLE_FONTS: &str = "Google Fonts";
pub const FONTSOURCE: &str = "Fontsource";
pub fn catalog_loading() -> &'static str {
    pick("Cargando el catálogo…", "Loading the catalog…")
}
pub fn no_fonts_found() -> &'static str {
    pick("Ninguna familia coincide.", "No family matches.")
}

/// The catalog could not be loaded and there is no cached copy.
pub fn catalog_failed(error: &str) -> String {
    say!(
        "No se pudo cargar el catálogo: {error}",
        "The catalog could not be loaded: {error}"
    )
}

/// A catalog family is being downloaded.
pub fn font_downloading(family: &str) -> String {
    say!("Descargando «{family}»…", "Downloading “{family}”…")
}

/// A catalog family was embedded in the document.
pub fn font_embedded(family: &str) -> String {
    say!(
        "«{family}» se incrustó en el documento",
        "“{family}” was embedded in the document"
    )
}

/// A catalog family could not be added.
pub fn font_failed(family: &str, error: &str) -> String {
    say!(
        "No se pudo añadir «{family}»: {error}",
        "“{family}” could not be added: {error}"
    )
}

pub fn original_size() -> &'static str {
    pick("Tamaño original", "Original size")
}
pub fn insert_image() -> &'static str {
    pick(
        "Insertar imagen (Ctrl+Mayús+K)",
        "Insert image (Ctrl+Shift+K)",
    )
}
/// Confirm button of the insert image dialog.
pub fn insert_image_confirm() -> &'static str {
    pick("Insertar", "Insert")
}
pub fn not_an_image() -> &'static str {
    pick(
        "Solo se pueden insertar imágenes PNG o JPEG.",
        "Only PNG or JPEG images can be inserted.",
    )
}

/// Status message after an image could not be read.
pub fn image_failed(path: &std::path::Path, error: &dyn std::fmt::Display) -> String {
    say!(
        "No se pudo insertar {}: {error}",
        "{} could not be inserted: {error}",
        path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into()
        )
    )
}

pub fn pen_discarded() -> &'static str {
    pick("Borrador de trazado descartado", "Path draft discarded")
}
pub fn path_hint() -> &'static str {
    pick(
        "Arrastra puntos o controles. Supr elimina el punto; Esc sale.",
        "Drag points or handles. Del removes the point; Esc leaves.",
    )
}
pub fn path_topology() -> &'static str {
    pick(
        "No se pueden eliminar puntos de un trazado con morph.",
        "Points cannot be removed from a path with a morph.",
    )
}

pub(crate) fn shape_channel() -> &'static str {
    pick("Forma", "Shape")
}
pub(crate) fn set_shape() -> &'static str {
    pick("Fijar forma aquí", "Set the shape here")
}
pub(crate) fn shape_hint() -> &'static str {
    pick(
        "En una clave de forma, doble clic o Intro sobre el trazado edita esa clave.",
        "On a shape key, double-click or Enter on the path edits that key.",
    )
}
pub(crate) fn constant_hint() -> &'static str {
    pick(
        "La interpolación constante no permite arrastrar controles.",
        "With constant interpolation the handles cannot be dragged.",
    )
}
pub(crate) const EASING_FIELDS: [&str; 4] = ["x1", "y1", "x2", "y2"];

// The floating panels.

pub fn panels() -> &'static str {
    pick("Paneles", "Panels")
}
pub fn panels_tidy() -> &'static str {
    pick("Ordenar a los lados", "Tidy to the sides")
}
pub fn panel_join() -> &'static str {
    pick("Juntar en pestañas", "Join as tabs")
}
pub fn panel_over() -> &'static str {
    pick("Encima", "Above")
}
pub fn panel_under() -> &'static str {
    pick("Debajo", "Below")
}
pub fn panel_before() -> &'static str {
    pick("A la izquierda", "To the left")
}
pub fn panel_after() -> &'static str {
    pick("A la derecha", "To the right")
}
pub fn panel_dock() -> &'static str {
    pick("Acoplar", "Dock")
}
pub fn panel_left() -> &'static str {
    pick("Al lado izquierdo", "To the left side")
}
pub fn panel_right() -> &'static str {
    pick("Al lado derecho", "To the right side")
}
pub fn panel_bottom() -> &'static str {
    pick("Abajo", "To the bottom")
}
pub fn panel_up() -> &'static str {
    pick("Subir", "Move up")
}
pub fn panel_down() -> &'static str {
    pick("Bajar", "Move down")
}
pub fn panel_step_left() -> &'static str {
    pick("Un lugar a la izquierda", "One place to the left")
}
pub fn panel_step_right() -> &'static str {
    pick("Un lugar a la derecha", "One place to the right")
}
pub fn panel_stick_under() -> &'static str {
    pick("Pegar debajo", "Join under")
}
pub fn panel_stick_over() -> &'static str {
    pick("Pegar encima", "Join over")
}
pub fn panel_stick_to(name: &str) -> String {
    say!("Pegar debajo de {name}", "Join under {name}")
}
pub fn panel_float() -> &'static str {
    pick("Dejar flotando", "Leave floating")
}
pub fn panel_larger() -> &'static str {
    pick("Agrandar", "Larger")
}
pub fn panel_smaller() -> &'static str {
    pick("Reducir", "Smaller")
}
pub fn panel_usual_size() -> &'static str {
    pick("Tamaño de siempre", "Usual size")
}
pub fn panel_join_with(name: &str) -> String {
    say!("Juntar con {name}", "Join with {name}")
}
pub fn panel_close() -> &'static str {
    pick("Cerrar panel", "Close panel")
}
pub fn panel_return() -> &'static str {
    pick("Devolver a propiedades", "Return to properties")
}
pub fn panel_fold() -> &'static str {
    pick("Plegar", "Fold")
}
pub fn panel_unfold() -> &'static str {
    pick("Desplegar", "Unfold")
}
pub fn panel_mine() -> &'static str {
    pick("Míos", "Mine")
}
pub fn panel_keep_mine() -> &'static str {
    pick(
        "Copiar a Míos, para todos los documentos",
        "Copy to Mine, for every document",
    )
}
pub fn panel_forget() -> &'static str {
    pick(
        "Eliminar; los objetos conservan su aspecto",
        "Delete; the objects keep how they look",
    )
}
pub fn panel_add_color() -> &'static str {
    pick("Guardar un color", "Save a color")
}
pub fn panel_add_text() -> &'static str {
    pick(
        "Guardar la letra del texto elegido",
        "Save the type of the selected text",
    )
}
pub fn panel_needs_text() -> &'static str {
    pick(
        "Elige un texto para guardar su letra",
        "Select a text to save its type",
    )
}
pub fn panel_add_preset() -> &'static str {
    pick(
        "Guardar el aspecto de lo elegido",
        "Save the look of the selection",
    )
}
pub fn panel_needs_layer() -> &'static str {
    pick(
        "Elige un objeto para guardar su aspecto",
        "Select an object to save its look",
    )
}
pub fn panel_no_presets() -> &'static str {
    pick(
        "Guarda el aspecto de un objeto y arrástralo a otros: cambia cómo se ven, no su tamaño ni su sitio.",
        "Save the look of an object and drag it onto others: it changes how they look, not their size or place.",
    )
}
pub fn panel_update_preset() -> &'static str {
    pick("Actualizar con lo elegido", "Update from the selection")
}
pub fn panel_no_images() -> &'static str {
    pick(
        "Aquí salen las imágenes que hay en el documento.",
        "The images in the document appear here.",
    )
}
pub fn panel_no_section() -> &'static str {
    pick(
        "Lo que has elegido no tiene estas propiedades.",
        "What you selected does not have these properties.",
    )
}
pub fn panel_add_curve() -> &'static str {
    pick("Guardar la curva actual", "Save the current curve")
}
pub fn preset() -> &'static str {
    pick("Preajuste", "Preset")
}
pub fn same_place_and_size() -> &'static str {
    pick("Mismo sitio y tamaño", "Same place and size")
}
pub fn preset_change_all() -> &'static str {
    pick("Cambiarlos también", "Change them too")
}
pub fn preset_only_save() -> &'static str {
    pick("Solo guardar el preajuste", "Only save the preset")
}
pub fn curve_linear() -> &'static str {
    pick("Lineal", "Linear")
}
pub fn curve_soft() -> &'static str {
    pick("Suave", "Smooth")
}
pub fn curve_arrive() -> &'static str {
    pick("Llega", "Arrives")
}
pub fn curve_leave() -> &'static str {
    pick("Sale", "Leaves")
}
pub fn curve_bounce() -> &'static str {
    pick("Rebota", "Bounces")
}
pub fn curve_pull() -> &'static str {
    pick("Tira", "Pulls back")
}
pub fn live_again() -> &'static str {
    pick("Volver al principio", "Back to the start")
}
pub fn live_animation() -> &'static str {
    pick("La animación, sin parar", "The animation, without stopping")
}
pub fn live_prototype() -> &'static str {
    pick("Prueba: púlsalo aquí", "Try it: click it here")
}
/// The title of a panel.
pub fn panel_name(kind: PanelKind) -> &'static str {
    match kind {
        PanelKind::Colors => pick("Colores", "Colors"),
        PanelKind::Styles => pick("Estilos", "Styles"),
        PanelKind::Presets => pick("Preajustes", "Presets"),
        PanelKind::Components => pick("Componentes", "Components"),
        PanelKind::Images => pick("Imágenes", "Images"),
        PanelKind::Align => pick("Alinear", "Align"),
        PanelKind::Curves => pick("Curvas", "Curves"),
        PanelKind::Live => pick("En vivo", "Live"),
        PanelKind::Map => pick("Mapa", "Map"),
        PanelKind::History => pick("Historial", "History"),
        PanelKind::Place => pick("Posición y tamaño", "Position and size"),
        PanelKind::Text => pick("Texto", "Text"),
        PanelKind::Layout => pick("Autodiseño", "Auto layout"),
        PanelKind::Picture => pick("Imagen", "Image"),
        PanelKind::Fill => pick("Relleno", "Fill"),
        PanelKind::Stroke => pick("Trazo", "Stroke"),
        PanelKind::Effects => pick("Efectos", "Effects"),
        PanelKind::Resizing => pick("Al cambiar de tamaño", "When resizing"),
        PanelKind::Shared => pick("Estilos y componente", "Styles and component"),
        PanelKind::Pages => pages(),
        PanelKind::Layers => layers(),
        PanelKind::Properties => properties(),
        PanelKind::Timeline => pick("Línea de tiempo", "Timeline"),
        PanelKind::States => pick("Estados", "States"),
        PanelKind::Interactions => interactions(),
    }
}
pub fn corners() -> &'static str {
    pick("Esquinas", "Corners")
}
pub fn image_layer_name(number: u64) -> String {
    say!("Imagen {number}", "Image {number}")
}
pub fn preset_question(users: usize) -> String {
    match users {
        1 => pick(
            "Un objeto lo usa. ¿Cambiarlo también?",
            "One object uses it. Change it too?",
        )
        .to_owned(),
        n => say!(
            "{n} objetos lo usan. ¿Cambiarlos también?",
            "{n} objects use it. Change them too?"
        ),
    }
}
/// What a step of the history did, from the name of its first operation.
pub fn step_name(operation: &str) -> &'static str {
    match operation {
        "" => pick("Al abrir", "As opened"),
        "add_node" => pick("Crear", "Create"),
        "delete_node" => pick("Eliminar", "Delete"),
        "duplicate_node" => pick("Duplicar", "Duplicate"),
        "set_bounds" => pick("Mover o cambiar tamaño", "Move or resize"),
        "move_node" => pick("Mover a otro marco", "Move to another frame"),
        "reorder_node" => pick("Cambiar orden", "Reorder"),
        "set_name" => pick("Cambiar nombre", "Rename"),
        "set_fill" | "set_gradient" => pick("Cambiar relleno", "Change fill"),
        "set_stroke" => pick("Cambiar trazo", "Change stroke"),
        "set_effects" => pick("Cambiar efectos", "Change effects"),
        "set_opacity" => pick("Cambiar opacidad", "Change opacity"),
        "set_corner_radius" => pick("Cambiar esquinas", "Change corners"),
        "set_text" => pick("Escribir", "Type"),
        "set_text_style" => pick("Cambiar letra", "Change type"),
        "set_visible" => pick("Mostrar u ocultar", "Show or hide"),
        "set_locked" => pick("Bloquear o desbloquear", "Lock or unlock"),
        "set_mark" => pick("Marcar con color", "Mark with a color"),
        "set_clips_content" => pick("Recortar contenido", "Clip content"),
        "set_layout" => pick("Cambiar autodiseño", "Change layout"),
        "group_nodes" => pick("Agrupar", "Group"),
        "ungroup_node" => pick("Desagrupar", "Ungroup"),
        "convert_to_path" | "set_path" => pick("Editar forma", "Edit shape"),
        "add_image_asset" => pick("Insertar imagen", "Insert image"),
        "set_image_scale_mode" => pick("Ajustar imagen", "Fit image"),
        "add_font_asset" => pick("Añadir fuente", "Add font"),
        "add_color_style" | "add_text_style" => pick("Guardar estilo", "Save style"),
        "update_color_style" | "update_text_style" => pick("Cambiar estilo", "Change style"),
        "link_style" => pick("Usar estilo", "Use style"),
        "delete_style" => pick("Eliminar guardado", "Delete saved"),
        "add_preset" | "update_preset" => pick("Guardar preajuste", "Save preset"),
        "apply_preset" => pick("Usar preajuste", "Use preset"),
        "create_component" => pick("Crear componente", "Create component"),
        "add_instance" => pick("Insertar componente", "Insert component"),
        "detach_instance" => pick("Separar componente", "Detach component"),
        "reset_overrides" => pick("Restablecer componente", "Reset component"),
        "add_variant" | "set_variant_properties" | "set_instance_main" => {
            pick("Cambiar variante", "Change variant")
        }
        "set_keyframe"
        | "set_sequence_keyframe"
        | "set_morph_keyframe"
        | "set_paint_keyframe"
        | "set_sequence_morph_keyframe" => pick("Poner clave", "Set key"),
        "remove_keyframe"
        | "remove_sequence_keyframe"
        | "remove_morph_keyframe"
        | "remove_paint_keyframe"
        | "remove_sequence_morph_keyframe" => pick("Quitar clave", "Remove key"),
        "set_route" => pick("Cambiar ruta", "Change route"),
        "set_duration" => pick("Cambiar duración", "Change duration"),
        "add_sequence" | "remove_sequence" | "set_sequence_timing" => {
            pick("Cambiar secuencia", "Change sequence")
        }
        "set_prototype" => pick("Cambiar prototipo", "Change prototype"),
        _ => pick("Cambio", "Change"),
    }
}

// The space to design.

pub fn wheel() -> &'static str {
    pick("Rueda rápida", "Quick wheel")
}
pub fn wheel_hint() -> &'static str {
    pick(
        "Mantén pulsado el botón derecho y suelta sobre lo que quieras.",
        "Hold the right button and release it over what you want.",
    )
}
pub fn wheel_edit() -> &'static str {
    pick("Elegir qué lleva", "Choose what it has")
}
pub fn wheel_on() -> &'static str {
    pick("Activar la rueda", "Turn the wheel on")
}
pub fn wheel_off() -> &'static str {
    pick("Desactivar la rueda", "Turn the wheel off")
}
pub fn wheel_reset() -> &'static str {
    pick("Volver a la rueda inicial", "Back to the first wheel")
}
pub fn wheel_dot() -> &'static str {
    pick("Abre un panel", "Opens a panel")
}
pub fn wheel_tools() -> &'static str {
    pick("Figuras y herramientas", "Shapes and tools")
}
pub fn panels_floating() -> &'static str {
    pick("Paneles flotantes", "Floating panels")
}
pub fn wheel_place() -> &'static str {
    pick(
        "Arrástralo a la rueda o púlsalo",
        "Drag it to the wheel or click it",
    )
}
pub fn wheel_take() -> &'static str {
    pick("Quitar de la rueda", "Take off the wheel")
}
pub fn arrangement_title() -> &'static str {
    pick("Disposición", "Arrangement")
}
pub fn arrangement_right() -> &'static str {
    pick("A la derecha", "At the right")
}
pub fn my_arrangements() -> &'static str {
    pick("Mías", "Mine")
}
/// The first word of the name of a kept arrangement, before its number.
pub fn my_arrangement() -> &'static str {
    pick("Mía", "Mine")
}
pub fn keep_arrangement() -> &'static str {
    pick("Guardar disposición", "Save arrangement")
}
pub fn usual_arrangement() -> &'static str {
    pick("Volver a la original", "Back to the original")
}
pub fn arrangement_usual_back() -> &'static str {
    pick("Disposición original", "Original arrangement")
}
pub fn arrangement_chosen(name: &str) -> String {
    say!("Disposición «{name}»", "Arrangement “{name}”")
}
pub fn undo_arrangement() -> &'static str {
    pick("Deshacer", "Undo")
}
pub fn interface_title() -> &'static str {
    pick("Interfaz", "Interface")
}
pub fn back() -> &'static str {
    pick("Volver", "Back")
}
pub fn closed_badly(known: bool) -> &'static str {
    if known {
        pick(
            "Designer se cerró por un error la última vez",
            "Designer closed because of an error last time",
        )
    } else {
        pick(
            "Designer no se cerró bien la última vez",
            "Designer did not close properly last time",
        )
    }
}
pub fn report_kept() -> &'static str {
    pick(
        "Hay un informe guardado en este equipo.",
        "There is a report kept on this computer.",
    )
}
pub fn see_report() -> &'static str {
    pick("Ver el informe", "See the report")
}
pub fn closed_without_reason() -> &'static str {
    pick(
        "Se cerró sin decir por qué: pudo ser Windows, el controlador de la tarjeta gráfica o que alguien lo cerró a la fuerza.",
        "It closed without saying why: it may have been Windows, the graphics driver, or someone who forced it to close.",
    )
}
pub fn search_page() -> &'static str {
    pick("Buscar página", "Find a page")
}
pub fn layer_color() -> &'static str {
    pick("Color de la capa", "Layer color")
}
pub fn remove_mark() -> &'static str {
    pick("Quitar", "Remove")
}
pub fn mark_name(mark: designer_core::Mark) -> &'static str {
    use designer_core::Mark;
    match mark {
        Mark::Pink => pick("Rosa", "Pink"),
        Mark::Yellow => pick("Amarillo", "Yellow"),
        Mark::Green => pick("Verde", "Green"),
        Mark::Blue => pick("Azul", "Blue"),
        Mark::Purple => pick("Morado", "Purple"),
    }
}
pub fn search_layers() -> &'static str {
    pick("Buscar capas", "Find layers")
}
pub fn clear_search() -> &'static str {
    pick("Vaciar la búsqueda", "Clear the search")
}
pub fn no_layer_found() -> &'static str {
    pick("Ninguna capa coincide.", "No layer matches.")
}
pub fn only_kind(kind: crate::layers::Kind) -> &'static str {
    use crate::layers::Kind;
    match kind {
        Kind::Frame => pick("Solo los marcos", "Only frames"),
        Kind::Text => pick("Solo los textos", "Only texts"),
        Kind::Picture => pick("Solo las imágenes", "Only images"),
        Kind::Component => pick("Solo los componentes", "Only components"),
        Kind::Marked => pick(
            "Solo las marcadas con color",
            "Only those marked with a color",
        ),
    }
}
pub fn no_page_found() -> &'static str {
    pick("Ninguna página se llama así.", "No page has that name.")
}
pub fn pages_count(pages: usize) -> String {
    match pages {
        1 => pick("1 página", "1 page").to_owned(),
        _ => format!("{pages} {}", pick("páginas", "pages")),
    }
}
pub fn layers_count(layers: usize) -> String {
    format!("{layers} {}", pick("capas", "layers"))
}
pub fn all_pages() -> &'static str {
    pick("Todas las páginas", "All pages")
}
pub fn less() -> &'static str {
    pick("Menos", "Less")
}
pub fn more() -> &'static str {
    pick("Más", "More")
}
pub fn layer_actions() -> &'static str {
    pick("Acciones de la capa", "Layer actions")
}
pub fn position() -> &'static str {
    pick("Posición", "Position")
}
pub fn trigger() -> &'static str {
    pick("Cuándo pasa", "When it happens")
}
pub fn goes_to() -> &'static str {
    pick("A qué estado va", "The state it goes to")
}
pub fn focus_back() -> &'static str {
    pick("Volver con Esc", "Esc goes back")
}
pub fn focus_hint() -> &'static str {
    pick(
        "Pulsa algo para verlo de cerca",
        "Click something to see it closely",
    )
}
pub fn properties() -> &'static str {
    pick("Propiedades", "Properties")
}
pub fn time_range(from: u32, to: u32) -> String {
    say!("{from} a {to} ms", "{from} to {to} ms")
}
/// Name of what is in a part of the wheel.
pub fn wheel_item(item: designer_engine::preferences::WheelItem) -> &'static str {
    use designer_engine::preferences::WheelItem;
    match item {
        WheelItem::Frame => pick("Marco", "Frame"),
        WheelItem::Rectangle => pick("Rectángulo", "Rectangle"),
        WheelItem::Ellipse => pick("Elipse", "Ellipse"),
        WheelItem::Text => pick("Texto", "Text"),
        WheelItem::Pen => pick("Pluma", "Pen"),
        WheelItem::Image => pick("Imagen", "Image"),
        WheelItem::Panel(kind) => panel_name(kind),
    }
}
/// Name of an interface and what it is like.
pub fn interface(
    interface: designer_engine::preferences::Interface,
) -> (&'static str, &'static str) {
    use designer_engine::preferences::Interface;
    match interface {
        Interface::ByHand => (pick("A mano", "At hand"), pick("Predeterminado", "Default")),
        Interface::Clear => (
            pick("Despejado", "Clear"),
            pick("El lienzo, entero", "The whole canvas"),
        ),
        Interface::Focus => (
            pick("Foco", "Focus"),
            pick("Una pieza a la vez", "One piece at a time"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_label_is_present_and_unique_within_its_group() {
        fn check(labels: &[&str]) {
            for (index, label) in labels.iter().enumerate() {
                assert!(!label.trim().is_empty());
                assert!(!labels[..index].contains(label), "duplicate label {label}");
            }
        }
        check(&Screen::ALL.map(Screen::label));
        check(&Tool::ALL.map(Tool::label));
        check(&NarrowPanel::ALL.map(NarrowPanel::label));
    }
}
