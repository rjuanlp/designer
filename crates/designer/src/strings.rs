//! Interface text. The initial language is Spanish; keeping every label here
//! prepares the interface for translation. All copy is original.

use std::{fmt::Display, path::Path};

use designer_core::NodeKind;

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
            Self::Design => "Diseñar",
            Self::Animate => "Animar",
            Self::Preview => "Prototipar",
        }
    }

    /// The task that starts a document in this mode.
    pub fn task(self) -> &'static str {
        match self {
            Self::Design => "Diseñar una pantalla",
            Self::Animate => "Crear una animación",
            Self::Preview => "Hacer un prototipo",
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
}

impl Dialog {
    /// Every window, for tests.
    #[cfg(test)]
    pub const ALL: [Self; 3] = [Self::Documents, Self::Import, Self::Settings];

    /// Window title.
    pub fn title(self) -> &'static str {
        match self {
            Self::Documents => "¿Qué quieres hacer?",
            Self::Import => "Importar",
            Self::Settings => "Configuración",
        }
    }
}

/// Sections of the settings window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    /// Light or dark, and the theme.
    Appearance,
    /// Keyboard shortcuts.
    Shortcuts,
    /// Agents and graphics.
    System,
}

impl SettingsTab {
    /// Every section, in order.
    pub const ALL: [Self; 3] = [Self::Appearance, Self::Shortcuts, Self::System];

    /// Tab label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Apariencia",
            Self::Shortcuts => "Atajos",
            Self::System => "Sistema",
        }
    }
}

/// Name of a theme.
pub fn accent_label(accent: designer_engine::preferences::Accent) -> &'static str {
    use designer_engine::preferences::Accent;
    match accent {
        Accent::Plum => "Ciruela",
        Accent::Sea => "Mar",
        Accent::Raspberry => "Frambuesa",
        Accent::Cream => "Crema",
        Accent::Forest => "Bosque",
        Accent::Cobalt => "Cobalto",
        Accent::Midnight => "Medianoche",
        Accent::Graphite => "Grafito",
        Accent::Clay => "Arcilla",
        Accent::Lavender => "Lavanda",
    }
}

pub const OPEN_DOCUMENTS: &str = "Documentos";
pub const OPEN_IMPORT: &str = "Importar un archivo";
pub const CLOSE_WINDOW: &str = "Cerrar";
pub const FILE_MENU: &str = "Guardar y ubicación";
pub const YOUR_DOCUMENTS: &str = "Tus documentos";
pub const CURRENT_BEHIND: &str = "Abierto detrás";
pub const CURRENT_BEHIND_UNSAVED: &str = "Abierto detrás. Sin guardar";
pub const FILE_MISSING: &str = "No se encuentra el archivo";
pub const FILE_UNREADABLE: &str = "No se puede leer";
pub const START_HINT: &str = "Elige una tarea o abre un documento";
/// Name of the frame a new task starts with.
pub const FIRST_FRAME: &str = "Pantalla";
pub const APPEARANCE_MODE: &str = "Modo";
pub const THEME_HINT: &str = "El logotipo, los fondos y los tres modos cambian con el tema.";
pub const TOOLBAR_HANDLE: &str = "Arrastra para mover la barra. Doble clic la devuelve abajo";
pub const INTERACTIONS: &str = "Interacciones";
pub const NO_INTERACTIONS: &str =
    "Esta capa no tiene interacciones. Añade una con los botones de arriba.";
pub const SELECT_FOR_INTERACTION: &str = "Selecciona una capa para ver o crear sus interacciones.";
pub const TRY_INTERACTION: &str = "Probar interacción";
pub const TRANSITION_SHORTER: &str = "Acortar 50 ms";
pub const TRANSITION_LONGER: &str = "Alargar 50 ms";
pub const TRANSITION_EASING: &str = "Cambiar la curva";
pub const REMOVE_CHANGE: &str = "Quitar este cambio";
pub const POSITION_SIZE: &str = "Posición y tamaño";
pub const CURVE: &str = "Curva";
pub const RESIZING: &str = "Al redimensionar";
pub const STYLES_COMPONENT: &str = "Estilos y componente";
pub const CHANGE_EASING: &str = "Cambiar el tipo de curva";
pub const NO_CHANGES: &str = "Este estado se ve igual que el diseño.";
pub const TOGGLE_KEY: &str = "Poner o quitar una clave en este momento";
pub const NO_FILL_VALUE: &str = "sin relleno";

/// The hint under the documents while a project is open behind them.
pub fn back_to(name: &str) -> String {
    format!("Toca el fondo para seguir con {name}")
}

/// Event of an interaction.
pub fn trigger_label(trigger: designer_core::PrototypeTrigger) -> &'static str {
    use designer_core::PrototypeTrigger;
    match trigger {
        PrototypeTrigger::Click => "Al pulsar",
        PrototypeTrigger::Hover => "Al pasar",
        PrototypeTrigger::HoverLeave => "Al salir",
    }
}

/// Heading of the changes a prototype state makes.
pub fn changes_in(state: &str) -> String {
    format!("Cambia en «{state}»")
}

/// The states an interaction joins.
pub fn from_to(from: &str, to: &str) -> String {
    format!("{from} → {to}")
}

/// How long ago a file was changed.
pub fn ago(elapsed: std::time::Duration) -> String {
    let minutes = elapsed.as_secs() / 60;
    let plural =
        |n: u64, one: &str, many: &str| format!("Hace {n} {}", if n == 1 { one } else { many });
    match minutes {
        0 => "Hace un momento".to_owned(),
        1..60 => plural(minutes, "minuto", "minutos"),
        60..1440 => plural(minutes / 60, "hora", "horas"),
        1440..43200 => plural(minutes / 1440, "día", "días"),
        _ => plural(minutes / 43200, "mes", "meses"),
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
            Self::Move => "Mover",
            Self::Frame => "Marco",
            Self::Rectangle => "Rectángulo",
            Self::Ellipse => "Elipse",
            Self::Text => "Texto",
            Self::Pen => "Pluma",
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
            Self::Layers => "Capas",
            Self::Canvas => "Lienzo",
            Self::Inspector => "Propiedades",
        }
    }
}

/// User-facing name of a node kind.
pub fn kind_label(kind: &NodeKind) -> &'static str {
    match kind {
        NodeKind::Frame { .. } => "Marco",
        NodeKind::Group => "Grupo",
        NodeKind::Rectangle { .. } => "Rectángulo",
        NodeKind::Ellipse => "Elipse",
        NodeKind::Path { .. } => "Trazado",
        NodeKind::Text { .. } => "Texto",
        NodeKind::Image { .. } => "Imagen",
    }
}

pub const PAGES: &str = "Páginas";
pub const ADD_PAGE: &str = "Añadir página";
pub const DELETE_PAGE: &str = "Eliminar la página actual";
pub const PAGE_DELETED: &str = "Página eliminada. Ctrl+Z la recupera.";
pub const MOVE_PAGE_UP: &str = "Mover arriba";
pub const MOVE_PAGE_DOWN: &str = "Mover abajo";

/// Name of a copied page.
pub fn page_copy_name(name: &str) -> String {
    format!("{name} (copia)")
}

/// Name given to a new page.
pub fn page_name(number: usize) -> String {
    format!("Página {number}")
}
pub const LAYERS: &str = "Capas";
pub const LOCKED: &str = "Bloqueada";

/// Read by screen readers.
pub const NOTHING_SELECTED: &str = "Ninguna capa seleccionada";
/// Heading of the properties while no layer is selected.
pub const CANVAS: &str = "Lienzo";
pub const CANVAS_COLOR: &str = "Color del lienzo";
/// Canvas colors offered beside the field.
pub const CANVAS_COLORS: [(&str, [u8; 3]); 6] = [
    ("Blanco", [255, 255, 255]),
    ("Gris claro", [245, 245, 245]),
    ("Gris", [229, 229, 229]),
    ("Gris oscuro", [68, 68, 68]),
    ("Carbón", [30, 31, 36]),
    ("Negro", [0, 0, 0]),
];
pub const NAME: &str = "Nombre";
pub const KIND: &str = "Tipo";
pub const POSITION_X: &str = "X";
pub const POSITION_Y: &str = "Y";
pub const WIDTH: &str = "Ancho";
pub const HEIGHT: &str = "Alto";
pub const RADIUS: &str = "Radio";
pub const FILL: &str = "Relleno";
pub const NO_FILL: &str = "Sin relleno";
pub const OPACITY: &str = "Opacidad";
pub const CONTENT: &str = "Contenido";
pub const VISIBLE: &str = "Visible";
pub const YES: &str = "Sí";
pub const NO: &str = "No";

pub const TIMELINE: &str = "Línea de tiempo";
pub const NO_ANIMATIONS: &str = "Este documento todavía no tiene animaciones.";
pub const PLAY: &str = "Reproducir";
/// Stable playback announcement while the clock is running.
pub const PLAYING: &str = "Reproduciendo";
pub const PAUSE: &str = "Pausar";
pub const BASE_VALUES: &str = "Editar base";
pub const TIME_BACK: &str = "Retroceder 100 ms";
pub const TIME_FORWARD: &str = "Avanzar 100 ms";
pub const DURATION: &str = "Duración";
pub const DURATION_LESS: &str = "Acortar la duración 500 ms";
pub const DURATION_MORE: &str = "Alargar la duración 500 ms";
pub const ADD_KEY: &str = "Añadir clave";
pub const REPLACE_KEY: &str = "Actualizar clave";
pub const REMOVE_KEY: &str = "Quitar clave";
pub const LINEAR: &str = "Lineal";
pub const CONSTANT: &str = "Constante";
pub const EASE_IN: &str = "Entrada suave";
pub const EASE_OUT: &str = "Salida suave";
pub const EASE_IN_OUT: &str = "Entrada/salida suave";
pub const EASE_CUSTOM: &str = "Curva personalizada";
pub const ANIMATION_SELECT: &str = "Selecciona una capa para crear claves.";
pub const ANIMATION_EDIT_HINT: &str =
    "Estás viendo un momento de la animación. Usa Editar base para dibujar o mover capas.";
pub const MAIN_SEQUENCE: &str = "Principal";
pub const ADD_SEQUENCE: &str = "Añadir secuencia";
pub const REMOVE_SEQUENCE: &str = "Quitar secuencia";
pub const PROTOTYPE_STATES: &str = "Estados interactivos";
pub const CREATE_HOVER_STATE: &str = "Crear estado al pasar";
pub const CREATE_CLICK_STATE: &str = "Crear estado al pulsar";
pub const PREVIEW_INITIAL: &str = "Inicial";
pub const PREVIEW_SELECT_NODE: &str = "Selecciona una capa en el panel para crear su interacción.";
pub const PROTOTYPE_STATE_LIMIT: &str = "No se pueden crear más estados en esta página.";
pub const PROTOTYPE_TRIGGER_EXISTS: &str =
    "Esta capa ya tiene una interacción para ese disparador desde el estado inicial.";
pub const PROTOTYPE_STATE_CREATED: &str = "Se añadió el estado interactivo.";
pub const PROTOTYPE_STATE_REMOVED: &str = "Se quitó el estado interactivo.";
pub const REMOVE_PROTOTYPE_STATE: &str = "Quitar estado activo";
pub const IMPORT_DESCRIPTION: &str =
    "Carga JSON estructurado de Figma. Revisa las pérdidas antes de abrirlo como documento.";
pub const IMPORT_PICK_FILE: &str = "Elegir archivo JSON";
pub const IMPORT_APPLY: &str = "Abrir como documento";
pub const IMPORT_LOADING: &str = "Leyendo y validando el archivo…";
pub const IMPORT_NO_RESULT: &str = "Selecciona un archivo JSON estructurado para empezar.";
pub const IMPORT_REPORT: &str = "Informe de migración";
pub const IMPORT_WARNINGS: &str = "Elementos que requieren revisión";
pub const IMPORT_NO_WARNINGS: &str = "No se detectaron pérdidas en los elementos importados.";
pub fn import_more_warnings(count: usize) -> String {
    format!("Se muestran los primeros 100 de {count} avisos.")
}

pub fn import_omitted_warnings(count: usize) -> String {
    format!("No se muestran los detalles de otros {count} avisos por el límite del informe.")
}

pub fn import_summary(nodes: usize, warnings: usize) -> String {
    format!("{nodes} capas preparadas · {warnings} avisos")
}

pub fn import_applied(nodes: usize, warnings: usize) -> String {
    format!("Documento importado: {nodes} capas · {warnings} avisos")
}

pub fn import_failed(error: &dyn Display) -> String {
    format!("No se pudo importar el archivo. Detalle: {error}")
}

pub fn property_label(property: designer_core::Property) -> &'static str {
    use designer_core::Property;
    match property {
        Property::X => POSITION_X,
        Property::Y => POSITION_Y,
        Property::Width => WIDTH,
        Property::Height => HEIGHT,
        Property::Opacity => OPACITY,
    }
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
        Easing::Constant => CONSTANT,
        Easing::Linear => LINEAR,
        Easing::EaseIn => EASE_IN,
        Easing::EaseOut => EASE_OUT,
        Easing::EaseInOut => EASE_IN_OUT,
        Easing::CubicBezier { .. } => EASE_CUSTOM,
    }
}

pub const UNDO: &str = "Deshacer";
pub const REDO: &str = "Rehacer";
pub const DELETE_SELECTION: &str = "Eliminar capa seleccionada";
pub const SAVE: &str = "Guardar";

pub const CANVAS_PREPARING: &str = "Preparando el lienzo…";
pub const CANVAS_UNAVAILABLE: &str = "No se puede mostrar el lienzo";

/// Name of a document that has no file yet.
pub const UNTITLED: &str = "Sin título";
pub const SAVE_AS_KEYS: &str = "Ctrl+Mayús+S";
pub const NOT_SAVED_YET: &str = "Todavía no se ha guardado en un archivo.";
pub const NEW_DOCUMENT: &str = "Nuevo documento";
pub const OPEN_DOCUMENT: &str = "Abrir un archivo .dsg…";
pub const SAVE_AS: &str = "Guardar como…";
pub const NO_RECENT_DOCUMENTS: &str = "Todavía no hay documentos recientes.";
pub const UNSAVED_TITLE: &str = "Hay cambios sin guardar";
pub const UNSAVED_DETAIL: &str = "Si continúas, los cambios de este documento se perderán.";
pub const DISCARD: &str = "Descartar cambios";
pub const KEEP_EDITING: &str = "Seguir editando";
pub const RECOVERY_TITLE: &str = "Hay una sesión recuperable";
pub const RECOVER: &str = "Recuperar";
pub const RECOVERY_DISCARD: &str = "Descartar recuperación";
pub const RECOVERY_KEEP: &str = "Dejar intacta";

pub fn recovery_detail(name: &str, path: Option<&Path>) -> String {
    match path {
        Some(path) => format!(
            "Se encontró una copia sin guardar de «{name}», procedente de {}.",
            path.display()
        ),
        None => format!("Se encontró una copia sin guardar de «{name}»."),
    }
}

pub fn recovery_invalid(detail: &dyn Display) -> String {
    format!(
        "No se pudo validar una copia de recuperación. No se borrará sin tu decisión. Detalle: {detail}"
    )
}

pub fn recovery_failed(detail: &dyn Display) -> String {
    format!("No se pudo completar la recuperación. Detalle: {detail}")
}

pub fn recovery_save_failed(detail: &dyn Display) -> String {
    format!("No se pudo guardar la copia de recuperación. Detalle: {detail}")
}

pub fn preferences_save_failed(detail: &dyn Display) -> String {
    format!("No se pudieron guardar las preferencias. Detalle: {detail}")
}

/// Status after a successful save.
pub fn saved(path: Option<&Path>) -> String {
    match path {
        Some(path) => format!("Guardado en {}", path.display()),
        None => "Guardado".to_owned(),
    }
}

/// Status after a failed save. The technical reason is kept in English.
pub fn save_failed(error: &designer_engine::dsg::DsgError) -> String {
    if matches!(error, designer_engine::dsg::DsgError::Locked { .. }) {
        return DOCUMENT_LOCKED.to_owned();
    }
    format!("No se pudo guardar; el archivo anterior no ha cambiado. Detalle: {error}")
}

/// Status after a file could not be opened.
pub fn open_failed(path: &Path, error: &designer_engine::dsg::DsgError) -> String {
    if matches!(error, designer_engine::dsg::DsgError::Locked { .. }) {
        return DOCUMENT_LOCKED.to_owned();
    }
    format!("No se pudo abrir {}. Detalle: {error}", path.display())
}

/// Status after a change was rejected by the document model.
pub fn change_failed(error: &dyn Display) -> String {
    format!("No se pudo aplicar el cambio. Detalle: {error}")
}

/// Status after the system file dialog failed.
pub fn dialog_failed(error: &dyn Display) -> String {
    format!("No se pudo mostrar el diálogo de archivos. Detalle: {error}")
}
pub const OPEN_SAMPLE: &str = "Abrir el documento de ejemplo";

pub const THEME: &str = "Tema";
pub const THEME_DARK: &str = "Oscuro";
pub const THEME_LIGHT: &str = "Claro";
pub const GRAPHICS: &str = "Gráficos";
pub const GRAPHICS_ADAPTER: &str = "Adaptador";
pub const GRAPHICS_UNAVAILABLE: &str = "No disponible";
pub const AGENTS: &str = "Agentes";
pub const AGENT_PIPE: &str = "Pipe de la sesión abierta";
pub const AGENT_CONNECT: &str = "Conectar al documento abierto";
pub const AGENT_OPEN: &str = "Abrir una sesión independiente";
pub const AGENT_CONNECT_COMMAND: &str = "designer-mcp --connect";
pub const AGENT_OPEN_COMMAND: &str = "designer-mcp --open <archivo.dsg>";
pub const MCP_UPDATED: &str = "El documento se actualizó desde un cliente MCP.";

pub const MCP_TAKEN: &str =
    "Otra ventana de Designer usa la conexión con asistentes (MCP); esta no los atiende.";

pub fn preferences_load_failed(error: &impl std::fmt::Display) -> String {
    format!(
        "No se pudieron leer las preferencias guardadas; se usan los valores predeterminados. Detalle: {error}"
    )
}

/// Keyboard shortcuts by group.
pub const SHORTCUT_GROUPS: [(&str, &[(&str, &str)]); 2] = [
    (
        "Archivo y edición",
        &[
            ("Guardar", "Ctrl+S"),
            ("Guardar como", "Ctrl+Mayús+S"),
            ("Abrir un archivo", "Ctrl+O"),
            ("Nuevo documento", "Ctrl+N"),
            ("Deshacer", "Ctrl+Z"),
            ("Rehacer", "Ctrl+Y"),
            ("Seleccionar todo", "Ctrl+A"),
            ("Sumar a la selección", "Mayús+clic"),
            ("Elegir uno a uno, también en grupos", "Ctrl+clic"),
            ("Duplicar", "Ctrl+D"),
            ("Agrupar", "Ctrl+G"),
            ("Desagrupar", "Ctrl+Mayús+G"),
            ("Cambiar nombre", "F2"),
            ("Borrar lo seleccionado", "Supr"),
            ("Insertar imagen", "Ctrl+Mayús+K"),
            ("Crear componente", "Ctrl+Alt+K"),
            ("Auto layout", "Mayús+A"),
            ("Cancelar o cerrar", "Esc"),
        ],
    ),
    (
        "Vista y teclado",
        &[
            ("Ajustar al contenido", "Ctrl+0"),
            ("Zoom al 100 %", "Ctrl+1"),
            ("Acercar", "Ctrl++"),
            ("Alejar", "Ctrl+-"),
            ("Cambiar el zoom", "Ctrl+rueda"),
            ("Desplazar el lienzo", "Espacio+arrastre"),
            ("Diseñar o animar", "Ctrl+T"),
            ("Tema claro u oscuro", "Ctrl+Mayús+L"),
            ("Mover el foco", "Tab"),
            ("Activar el control", "Intro"),
            ("Recorrer una lista", "Flechas"),
            ("Contraer o ampliar capas", "← →"),
        ],
    ),
];

/// Accessibility navigation group.
pub const SECTIONS: &str = "Secciones";
/// Accessibility toolbar group.
pub const TOOLS_ACTIONS: &str = "Herramientas y acciones";

/// Document lock error.
pub const DOCUMENT_LOCKED: &str =
    "Otro proceso tiene abierto este documento. Cierra esa sesión antes de abrirlo o guardarlo.";

/// Inspector validation feedback.
pub const INVALID_PROPERTY: &str = "Valor no válido. Se ha restaurado el valor anterior.";
pub const CLIPS_CONTENT: &str = "Recortar contenido";
pub const RESET_OVERRIDE: &str = "Restablecer propiedad";
pub const ADD_FILL: &str = "Añadir relleno";
pub const HIDE_LAYER: &str = "Ocultar capa";
pub const SHOW_LAYER: &str = "Mostrar capa";
pub const LOCK_LAYER: &str = "Bloquear capa";
pub const UNLOCK_LAYER: &str = "Desbloquear capa";
pub const FOLD_LAYER: &str = "Contraer";
pub const UNFOLD_LAYER: &str = "Ampliar";
pub const FOLD_ALL: &str = "Contraer todas";
pub const UNFOLD_ALL: &str = "Ampliar todas";
pub const SELECT_ALL: &str = "Seleccionar todo";
pub const RENAME: &str = "Cambiar nombre";
pub const DUPLICATE: &str = "Duplicar";
pub const GROUP: &str = "Agrupar";
pub const UNGROUP: &str = "Desagrupar";
/// Name of a new group.
pub const GROUP_NAME: &str = "Grupo";
pub const TO_FRONT: &str = "Traer al frente";
pub const RAISE: &str = "Subir";
pub const LOWER: &str = "Bajar";
pub const TO_BACK: &str = "Enviar al fondo";
pub const SHOW: &str = "Mostrar";
pub const HIDE: &str = "Ocultar";
pub const LOCK: &str = "Bloquear";
pub const UNLOCK: &str = "Desbloquear";
pub const MAKE_COMPONENT: &str = "Crear componente";
pub const MENU_ADD_AUTO_LAYOUT: &str = "Añadir auto layout";
pub const MENU_REMOVE_AUTO_LAYOUT: &str = "Quitar auto layout";
pub const DELETE: &str = "Eliminar";
/// What is being dragged in the tree when it is more than one layer.
pub fn layers_moving(count: usize) -> String {
    format!("{count} capas")
}
/// Value of a property that differs between the selected layers.
pub const MIXED: &str = "Varios";
pub fn layers_selected(count: usize) -> String {
    format!("{count} capas seleccionadas")
}
pub const RAISE_LAYER: &str = "Subir capa";
pub const LOWER_LAYER: &str = "Bajar capa";

pub const ZOOM_IN: &str = "Acercar";
pub const ZOOM_OUT: &str = "Alejar";
pub const ZOOM_FIT: &str = "Ajustar al contenido";
pub const ZOOM_RESET: &str = "Zoom al 100 %";

/// The zoom as a whole percentage, or a dash before the first frame.
pub fn zoom_percent(zoom: Option<f64>) -> String {
    match zoom {
        Some(zoom) => format!("{} %", (zoom * 100.0).round()),
        None => "—".to_owned(),
    }
}

pub const STROKE_COLOR: &str = "Trazo";
pub const STROKE_WIDTH: &str = "Grosor";
pub const ADD_STROKE: &str = "A\u{00f1}adir trazo";
pub const REMOVE_STROKE: &str = "Quitar trazo";
pub const CONVERT_PATH: &str = "Convertir en trazado";

pub const TEXT_COLOR: &str = "Color";
pub const FONT_FAMILY: &str = "Fuente";
pub const FONT_SIZE: &str = "Tamaño";
pub const FONT_WEIGHT: &str = "Peso";
pub const ITALIC: &str = "Cursiva";
pub const LINE_HEIGHT: &str = "Interlineado";
pub const LETTER_SPACING: &str = "Espaciado";
pub const TEXT_ALIGN: &str = "Alineación";
pub const TEXT_BOX: &str = "Cuadro";
pub const IMAGE_SCALE: &str = "Ajuste";
pub const FONT_NOT_INSTALLED: &str = "No instalada: se usa una fuente parecida";

/// Tooltip and accessible name of an inspector choice.
pub(crate) fn choice_label(choice: crate::inspector::Choice) -> &'static str {
    use crate::inspector::Choice;
    use crate::inspector::SizeMode;
    use designer_core::{
        HorizontalConstraint, ImageScaleMode, LayoutAlign, LayoutDirection, LayoutJustify,
        TextAlign, TextSizing, VerticalConstraint,
    };
    match choice {
        Choice::Align(TextAlign::Left) => "Alinear a la izquierda",
        Choice::Align(TextAlign::Center) => "Centrar",
        Choice::Align(TextAlign::Right) => "Alinear a la derecha",
        Choice::Align(TextAlign::Justify) => "Justificar",
        Choice::Sizing(TextSizing::AutoWidth) => "Ancho automático",
        Choice::Sizing(TextSizing::AutoHeight) => "Alto automático",
        Choice::Sizing(TextSizing::Fixed) => "Tamaño fijo",
        Choice::Scale(ImageScaleMode::Fill) => "Rellenar",
        Choice::Scale(ImageScaleMode::Fit) => "Ajustar",
        Choice::Scale(ImageScaleMode::Stretch) => "Estirar",
        Choice::Direction(LayoutDirection::Horizontal) => "Fila",
        Choice::Direction(LayoutDirection::Vertical) => "Columna",
        Choice::CrossAlign(LayoutAlign::Start) | Choice::Justify(LayoutJustify::Start) => "Inicio",
        Choice::CrossAlign(LayoutAlign::Center) | Choice::Justify(LayoutJustify::Center) => {
            "Centro"
        }
        Choice::CrossAlign(LayoutAlign::End) | Choice::Justify(LayoutJustify::End) => "Final",
        Choice::Justify(LayoutJustify::SpaceBetween) => "Repartir",
        Choice::Width(SizeMode::Fixed) | Choice::Height(SizeMode::Fixed) => "Fijo",
        Choice::Width(SizeMode::Hug) | Choice::Height(SizeMode::Hug) => "Ajustar",
        Choice::Width(SizeMode::Fill) | Choice::Height(SizeMode::Fill) => "Rellenar",
        Choice::Absolute(false) => "En el flujo",
        Choice::Absolute(true) => "Absoluta",
        Choice::Horizontal(HorizontalConstraint::Left) => "Izquierda",
        Choice::Horizontal(HorizontalConstraint::Right) => "Derecha",
        Choice::Horizontal(HorizontalConstraint::LeftRight)
        | Choice::Vertical(VerticalConstraint::TopBottom) => "Ambos",
        Choice::Horizontal(HorizontalConstraint::Center)
        | Choice::Vertical(VerticalConstraint::Center) => "Centro",
        Choice::Horizontal(HorizontalConstraint::Scale)
        | Choice::Vertical(VerticalConstraint::Scale) => "Escalar",
        Choice::Vertical(VerticalConstraint::Top) => "Arriba",
        Choice::Vertical(VerticalConstraint::Bottom) => "Abajo",
    }
}

/// Accessible name of a choice: the group it belongs to and its value,
/// since values such as "Centro" repeat across groups.
pub(crate) fn choice_accessible_label(choice: crate::inspector::Choice) -> String {
    use crate::inspector::Choice;
    let group = match choice {
        Choice::Align(_) | Choice::Sizing(_) | Choice::Scale(_) => {
            return choice_label(choice).into();
        }
        Choice::Direction(_) => LAYOUT_DIRECTION,
        Choice::CrossAlign(_) => LAYOUT_ALIGN,
        Choice::Justify(_) => LAYOUT_JUSTIFY,
        Choice::Width(_) => LAYOUT_WIDTH,
        Choice::Height(_) => LAYOUT_HEIGHT,
        Choice::Absolute(_) => LAYOUT_POSITION,
        Choice::Horizontal(_) => "Restricción horizontal",
        Choice::Vertical(_) => "Restricción vertical",
    };
    format!("{group}: {}", choice_label(choice))
}

pub const COMPONENT: &str = "Componente";
pub const CREATE_COMPONENT: &str = "Crear componente (Ctrl+Alt+K)";
pub const MAIN_COMPONENT: &str = "Principal";
pub const COMPONENT_SET: &str = "Conjunto de variantes";
pub const INSERT_INSTANCE: &str = "Insertar instancia";
pub const ADD_VARIANT: &str = "Añadir variante";
pub const GO_TO_MAIN: &str = "Ir al componente principal";
pub const RESET_OVERRIDES: &str = "Restablecer cambios";
pub const DETACH_INSTANCE: &str = "Separar instancia";
pub const INSIDE_INSTANCE: &str = "Parte de una instancia";
pub const MAIN_MISSING: &str = "Principal no encontrado";
pub const VARIANTS: &str = "Propiedades";

pub const COMPONENTS: &str = "Componentes y estilos";
pub const SHOW_COMPONENTS: &str = "Mostrar componentes y estilos";
pub const HIDE_COMPONENTS: &str = "Ocultar componentes y estilos";
pub const LIBRARY_EMPTY: &str = "Lo que cambias una vez y se actualiza en todo el documento.";
pub const LIBRARY_EMPTY_HINT: &str = "Para repetir una pieza, selecciona un marco y pulsa «Crear componente» (Ctrl+Alt+K). Para repetir un color, guárdalo desde la paleta.";
pub const LIBRARY_COMPONENTS: &str = "Componentes";
pub const LIBRARY_NO_COMPONENTS: &str = "Un componente es una pieza que repites, como un botón: al cambiar el original cambian sus copias.";
pub const LIBRARY_COLORS: &str = "Colores guardados";
pub const LIBRARY_NO_COLORS: &str =
    "Guarda un color desde la paleta: al cambiarlo aquí, cambia en todas las capas que lo usan.";
pub const LIBRARY_TEXTS: &str = "Textos guardados";
pub const LIBRARY_NO_TEXTS: &str =
    "Guarda la fuente y el tamaño de un texto para que varios los compartan.";
pub const LIBRARY_MISSING: &str = "Dependencias perdidas";
pub const LIBRARY_MISSING_HINT: &str =
    "Estas instancias siguen a un componente que ya no existe; conservan su último contenido.";
pub const LIBRARY_OVERRIDES: &str = "Instancias con cambios";
pub const GO_TO_LAYER: &str = "Mostrar en el lienzo";
pub const DELETE_STYLE: &str = "Eliminar estilo";
pub const UPDATE_TEXT_STYLE: &str = "Tomar el estilo del texto seleccionado";
pub const FILL_STYLE: &str = "Color guardado";
pub const STROKE_STYLE: &str = "Trazo guardado";
pub const TEXT_STYLE: &str = "Texto guardado";
pub const CREATE_STYLE: &str = "Guardar para usarlo en otras capas";
pub const UNLINK_STYLE: &str = "Dejar de seguirlo";
pub const OPEN_PALETTE: &str = "Abrir la paleta";
pub const PAGE_COLORS: &str = "Colores de la página";
pub const SAVED_COLORS: &str = "Colores guardados";
pub const SAVE_COLOR: &str = "Guardar este color";
pub const COLOR_OPACITY: &str = "Opacidad del color";
pub const FILL_SOLID: &str = "Color liso";
pub const GRADIENT_ADD: &str = "Añadir un color";
pub const GRADIENT_ADD_HERE: &str =
    "Pulsa para añadir un color; arrastra los que hay para moverlos";
pub const GRADIENT_REMOVE: &str = "Quitar este color";
pub const GRADIENT_ANGLE: &str = "Girar el degradado (Mayús: de 15 en 15 grados)";
pub const ARRANGE: &str = "Alinear y repartir";
pub const ARRANGE_GAP: &str = "Separación";
pub const ARRANGE_GAP_HINT: &str = "Espacio entre las capas de una fila o columna";
pub const ALIGN_LEFT: &str = "Alinear a la izquierda";
pub const ALIGN_CENTER_X: &str = "Centrar en horizontal";
pub const ALIGN_RIGHT: &str = "Alinear a la derecha";
pub const ALIGN_TOP: &str = "Alinear arriba";
pub const ALIGN_CENTER_Y: &str = "Centrar en vertical";
pub const ALIGN_BOTTOM: &str = "Alinear abajo";
pub const LINE_UP_ROW: &str = "Poner en fila, centradas";
pub const LINE_UP_COLUMN: &str = "Poner en columna, centradas";
pub const SPREAD_X: &str = "Repartir a lo ancho con el mismo espacio";
pub const SPREAD_Y: &str = "Repartir a lo alto con el mismo espacio";
pub const FONT_LAYER_GONE: &str = "el texto ya no existe";

/// The name of a kind of gradient.
pub fn gradient_name(kind: designer_core::GradientKind) -> &'static str {
    use designer_core::GradientKind;
    match kind {
        GradientKind::Linear => "Degradado lineal",
        GradientKind::Radial => "Degradado radial",
        GradientKind::Angular => "Degradado angular",
        GradientKind::Free => "Degradado personalizado",
    }
}

/// Which color of a gradient is being edited.
pub fn gradient_color(number: usize, count: usize) -> String {
    format!("Color {number} de {count}")
}

/// A component's page and how many instances use it.
pub fn library_place(page: &str, instances: usize) -> String {
    match instances {
        1 => format!("{page} · 1 instancia"),
        n => format!("{page} · {n} instancias"),
    }
}

/// How many layers use a style.
pub fn style_usage(layers: usize) -> String {
    match layers {
        0 => "Sin uso".to_owned(),
        1 => "1 capa".to_owned(),
        n => format!("{n} capas"),
    }
}

/// How many properties an instance overrides.
pub fn override_count(count: usize) -> String {
    match count {
        1 => "1 cambio".to_owned(),
        n => format!("{n} cambios"),
    }
}

/// Default name of a new style.
pub fn new_style_name(kind: &str, number: usize) -> String {
    format!("{kind} {number}")
}

/// Which main component an instance follows.
pub fn instance_of(main: &str) -> String {
    format!("Instancia de «{main}»")
}

pub const AUTO_LAYOUT: &str = "Auto layout";
pub const ADD_AUTO_LAYOUT: &str = "Añadir auto layout (Mayús+A)";
pub const REMOVE_AUTO_LAYOUT: &str = "Quitar auto layout (Mayús+A)";
pub const LAYOUT_DIRECTION: &str = "Dirección";
pub const LAYOUT_ALIGN: &str = "Alinear";
pub const LAYOUT_JUSTIFY: &str = "Distribuir";
pub const LAYOUT_WIDTH: &str = "Ancho";
pub const LAYOUT_HEIGHT: &str = "Alto";
pub const LAYOUT_POSITION: &str = "Posición";
pub const CONSTRAINT_H: &str = "Restr. horiz.";
pub const CONSTRAINT_V: &str = "Restr. vert.";
pub const GAP: &str = "Espacio";
pub const PADDING: &str = "Margen int.";

pub const FONT_CATALOG: &str = "Buscar fuentes (equipo y Google Fonts)";
pub const FONTS_LOCAL: &str = "En este equipo";
pub const FONTS_ONLINE: &str = "Google Fonts";
pub const CATALOG_LOADING: &str = "Cargando el catálogo…";
pub const NO_FONTS_FOUND: &str = "Ninguna familia coincide.";

/// The catalog could not be loaded and there is no cached copy.
pub fn catalog_failed(error: &str) -> String {
    format!("No se pudo cargar el catálogo: {error}")
}

/// A catalog family is being downloaded.
pub fn font_downloading(family: &str) -> String {
    format!("Descargando «{family}»…")
}

/// A catalog family was embedded in the document.
pub fn font_embedded(family: &str) -> String {
    format!("«{family}» se incrustó en el documento")
}

/// A catalog family could not be added.
pub fn font_failed(family: &str, error: &str) -> String {
    format!("No se pudo añadir «{family}»: {error}")
}

pub const ORIGINAL_SIZE: &str = "Tamaño original";
pub const INSERT_IMAGE: &str = "Insertar imagen (Ctrl+Mayús+K)";
/// Confirm button of the insert image dialog.
pub const INSERT_IMAGE_CONFIRM: &str = "Insertar";
pub const NOT_AN_IMAGE: &str = "Solo se pueden insertar imágenes PNG o JPEG.";

/// Status message after an image could not be read.
pub fn image_failed(path: &std::path::Path, error: &dyn std::fmt::Display) -> String {
    format!(
        "No se pudo insertar {}: {error}",
        path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into()
        )
    )
}

pub const PEN_DISCARDED: &str = "Borrador de trazado descartado";
pub const PATH_HINT: &str = "Arrastra puntos o controles. Supr elimina el punto; Esc sale.";
pub const PATH_TOPOLOGY: &str = "No se pueden eliminar puntos de un trazado con morph.";

pub(crate) const SHAPE_CHANNEL: &str = "Forma";
pub(crate) const SET_SHAPE: &str = "Fijar forma aquí";
pub(crate) const SHAPE_HINT: &str =
    "En una clave de forma, doble clic o Intro sobre el trazado edita esa clave.";
pub(crate) const CONSTANT_HINT: &str = "La interpolación constante no permite arrastrar controles.";
pub(crate) const EASING_FIELDS: [&str; 4] = ["x1", "y1", "x2", "y2"];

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
