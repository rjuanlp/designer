//! Interface icons.
//!
//! Every icon is an original 16x16 outline drawn for Designer and embedded in
//! the binary. The interface rasterizes them as alpha masks and tints them with the
//! element's text color, so the stroke color written here is irrelevant.

#[cfg(windows)]
use std::borrow::Cow;

/// An interface icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// Selection and move tool.
    Move,
    /// Frame tool.
    Frame,
    /// Rectangle tool.
    Rectangle,
    /// Ellipse tool.
    Ellipse,
    /// Text tool.
    Text,
    /// Pen tool.
    Pen,
    /// Undo.
    Undo,
    /// Redo.
    Redo,
    /// Save.
    Save,
    /// Save as.
    SaveAs,
    /// Shown layer.
    Eye,
    /// Hidden layer.
    EyeOff,
    /// Locked layer.
    Lock,
    /// Unlocked layer.
    Unlock,
    /// Raise in the layer order.
    ArrowUp,
    /// Lower in the layer order.
    ArrowDown,
    /// Start playback.
    Play,
    /// Pause playback.
    Pause,
    /// Add or increase.
    Plus,
    /// Decrease.
    Minus,
    /// Delete.
    Trash,
    /// New document.
    FilePlus,
    /// Open a document.
    FolderOpen,
    /// Sample document.
    Shapes,
    /// Step back.
    ChevronLeft,
    /// Step forward.
    ChevronRight,
    /// Write a keyframe.
    Key,
    /// Remove a keyframe.
    KeyOff,
    /// Add a sequence.
    SequenceAdd,
    /// Remove a sequence.
    SequenceRemove,
    /// Edit base values.
    Pencil,
    /// Hover interaction.
    PointerHover,
    /// Click interaction.
    PointerClick,
    /// Choose a file to import.
    Import,
    /// Confirm or apply.
    Check,
    /// Light theme.
    Sun,
    /// Dark theme.
    Moon,
    /// Timeline.
    Timeline,
    /// Reset to the inherited value.
    Reset,
    /// Remove the fill.
    FillNone,
    /// Add a fill.
    FillAdd,
    /// Checked toggle.
    ToggleOn,
    /// Unchecked toggle.
    ToggleOff,
    /// Zoom in.
    ZoomIn,
    /// Look for something.
    Search,
    /// Zoom out.
    ZoomOut,
    /// Fit the content in view.
    ZoomFit,
    /// A plain color.
    FillSolid,
    /// A gradient along a line.
    GradientLinear,
    /// A gradient from the center.
    GradientRadial,
    /// A gradient around the center.
    GradientAngular,
    /// A gradient with colors placed freely.
    GradientFree,
    /// Line up layers at the left.
    LayersLeft,
    /// Line up the middles of layers, side to side.
    LayersCenterX,
    /// Line up layers at the right.
    LayersRight,
    /// Line up layers at the top.
    LayersTop,
    /// Line up the middles of layers, top to bottom.
    LayersCenterY,
    /// Line up layers at the bottom.
    LayersBottom,
    /// Put layers in a row.
    LineRow,
    /// Put layers in a column.
    LineColumn,
    /// Leave the same room between layers, side to side.
    SpreadX,
    /// Leave the same room between layers, top to bottom.
    SpreadY,
    /// Width and height tied together.
    Link,
    /// Width and height on their own.
    Unlink,
    /// A quarter turn to the left.
    TurnLeft,
    /// A quarter turn to the right.
    TurnRight,
    /// A layer that looks to where its route goes.
    RouteFaces,
    /// A straight line between two places.
    RouteStraight,
    /// Align text to the left.
    AlignLeft,
    /// Center text.
    AlignCenter,
    /// Align text to the right.
    AlignRight,
    /// Justify text.
    AlignJustify,
    /// Text box grows with its content.
    AutoWidth,
    /// Text wraps and the box grows down.
    AutoHeight,
    /// Text box keeps its size.
    FixedSize,
    /// Image covers its box.
    ImageFill,
    /// Image fits inside its box.
    ImageFit,
    /// Image is stretched to its box.
    ImageStretch,
    /// Restore the image's pixel size.
    OriginalSize,
    /// Insert an image file.
    InsertImage,
    /// Browse font families.
    FontCatalog,
    /// Add or remove auto layout.
    AutoLayout,
    /// Make a component.
    Component,
    /// An instance of a component, in the layers panel.
    Instance,
    /// Insert an instance of a component.
    InstanceAdd,
    /// Add a variant to a component.
    VariantAdd,
    /// Select an instance's main component.
    GoToMain,
    /// Detach an instance from its component.
    Detach,
    /// Settings.
    Settings,
    /// A panel at the left.
    PanelLeft,
    /// A panel at the right.
    PanelRight,
    /// A panel under the canvas.
    PanelBottom,
    /// The bar of projects at the left of the window.
    BarSide,
    /// The bar of projects over the header.
    BarTop,
    /// Close a floating window.
    Close,
    /// Another window.
    Window,
    /// To a window that is open.
    ToWindow,
    /// Take out of the program.
    Export,
    /// Something opens below.
    ChevronDown,
    /// Something opens above.
    ChevronUp,
    /// A keyframe at the playhead.
    KeyFull,
    /// A keyframe.
    KeyEmpty,
    /// Copy a layer.
    Duplicate,
    /// Copy to the clipboard.
    Copy,
    /// Move to the clipboard.
    Cut,
    /// Add from the clipboard.
    Paste,
    /// Above every sibling layer.
    ToFront,
    /// Below every sibling layer.
    ToBack,
    /// Put layers in a group.
    Group,
    /// Take layers out of their group.
    Ungroup,
    /// A page or its canvas.
    Page,
    /// Fold the whole tree.
    FoldAll,
    /// Unfold the whole tree.
    UnfoldAll,
    /// How the window is arranged.
    Interface,
    /// Everything at once, as tiles.
    Tiles,
    /// Saved colors.
    Palette,
    /// Presets: a paint roller.
    Roller,
    /// Easing curves.
    Curve,
    /// The page in small.
    Map,
    /// What was done.
    History,
    /// The floating panels.
    Panels,
    /// Panels in order at the sides.
    Tidy,
    /// Rounded corners.
    Corner,
    /// Keep something for every document.
    KeepMine,
    /// A shadow behind a layer.
    DropShadow,
    /// A shadow inside a layer.
    InnerShadow,
    /// A layer out of focus.
    LayerBlur,
    /// What is behind a layer, out of focus.
    BackgroundBlur,
}

impl Icon {
    /// Every icon, for tests.
    pub const ALL: [Self; 128] = [
        Self::Tiles,
        Self::PanelLeft,
        Self::PanelRight,
        Self::PanelBottom,
        Self::Interface,
        Self::Palette,
        Self::Roller,
        Self::Curve,
        Self::Map,
        Self::History,
        Self::Panels,
        Self::Tidy,
        Self::Corner,
        Self::KeepMine,
        Self::Window,
        Self::ToWindow,
        Self::DropShadow,
        Self::InnerShadow,
        Self::LayerBlur,
        Self::BackgroundBlur,
        Self::FoldAll,
        Self::UnfoldAll,
        Self::FillSolid,
        Self::GradientLinear,
        Self::GradientRadial,
        Self::GradientAngular,
        Self::GradientFree,
        Self::LayersLeft,
        Self::LayersCenterX,
        Self::LayersRight,
        Self::LayersTop,
        Self::LayersCenterY,
        Self::LayersBottom,
        Self::LineRow,
        Self::LineColumn,
        Self::SpreadX,
        Self::SpreadY,
        Self::Settings,
        Self::BarSide,
        Self::BarTop,
        Self::Close,
        Self::ChevronDown,
        Self::ChevronUp,
        Self::KeyFull,
        Self::KeyEmpty,
        Self::Duplicate,
        Self::Copy,
        Self::Cut,
        Self::Paste,
        Self::ToFront,
        Self::ToBack,
        Self::Group,
        Self::Ungroup,
        Self::Page,
        Self::Component,
        Self::Instance,
        Self::InstanceAdd,
        Self::VariantAdd,
        Self::GoToMain,
        Self::Detach,
        Self::AutoLayout,
        Self::FontCatalog,
        Self::Link,
        Self::Unlink,
        Self::TurnLeft,
        Self::TurnRight,
        Self::RouteFaces,
        Self::RouteStraight,
        Self::AlignLeft,
        Self::AlignCenter,
        Self::AlignRight,
        Self::AlignJustify,
        Self::AutoWidth,
        Self::AutoHeight,
        Self::FixedSize,
        Self::ImageFill,
        Self::ImageFit,
        Self::ImageStretch,
        Self::OriginalSize,
        Self::InsertImage,
        Self::Move,
        Self::Frame,
        Self::Rectangle,
        Self::Ellipse,
        Self::Text,
        Self::Pen,
        Self::Undo,
        Self::Redo,
        Self::Save,
        Self::SaveAs,
        Self::Eye,
        Self::EyeOff,
        Self::Lock,
        Self::Unlock,
        Self::ArrowUp,
        Self::ArrowDown,
        Self::Play,
        Self::Pause,
        Self::Plus,
        Self::Minus,
        Self::Trash,
        Self::FilePlus,
        Self::FolderOpen,
        Self::Shapes,
        Self::ChevronLeft,
        Self::ChevronRight,
        Self::Key,
        Self::KeyOff,
        Self::SequenceAdd,
        Self::SequenceRemove,
        Self::Pencil,
        Self::PointerHover,
        Self::PointerClick,
        Self::Import,
        Self::Export,
        Self::Check,
        Self::Sun,
        Self::Moon,
        Self::Timeline,
        Self::Reset,
        Self::FillNone,
        Self::FillAdd,
        Self::ToggleOn,
        Self::ToggleOff,
        Self::ZoomIn,
        Self::Search,
        Self::ZoomOut,
        Self::ZoomFit,
    ];

    /// Asset path the icon is loaded from.
    pub fn path(self) -> &'static str {
        self.entry().0
    }

    /// The drawing inside the 16x16 view box.
    fn body(self) -> &'static str {
        self.entry().1
    }

    fn entry(self) -> (&'static str, &'static str) {
        match self {
            Self::Move => (
                "icons/move.svg",
                r#"<path d="M3 2 12.5 6.4 8.4 7.9 6.9 12Z"/><path d="M8.7 8.7 12.5 12.5"/>"#,
            ),
            Self::Frame => (
                "icons/frame.svg",
                r#"<path d="M5 1.5v13M11 1.5v13M1.5 5h13M1.5 11h13"/>"#,
            ),
            Self::Rectangle => (
                "icons/rectangle.svg",
                r#"<rect x="2.5" y="3.5" width="11" height="9" rx="1"/>"#,
            ),
            Self::Ellipse => ("icons/ellipse.svg", r#"<circle cx="8" cy="8" r="5.5"/>"#),
            Self::Text => (
                "icons/text.svg",
                r#"<path d="M3.5 4.5V3h9v1.5M8 3v10M6.2 13h3.6"/>"#,
            ),
            Self::Pen => (
                "icons/pen.svg",
                r#"<path d="M8 1.5 12 9 10.2 12.5H5.8L4 9ZM8 1.5V7.6M5.8 14.5h4.4"/><circle cx="8" cy="8.8" r="1.1"/>"#,
            ),
            Self::Undo => (
                "icons/undo.svg",
                r#"<path d="M5.5 3 2.5 6 5.5 9M2.5 6h7a3.5 3.5 0 0 1 0 7H7"/>"#,
            ),
            Self::Redo => (
                "icons/redo.svg",
                r#"<path d="M10.5 3 13.5 6 10.5 9M13.5 6h-7a3.5 3.5 0 0 0 0 7H9"/>"#,
            ),
            Self::Save => (
                "icons/save.svg",
                r#"<path d="M2.5 2.5H11L13.5 5v8.5h-11ZM5 2.5V6h5V2.5M4.5 13.5V9.5h7v4"/>"#,
            ),
            Self::SaveAs => (
                "icons/save-as.svg",
                r#"<path d="M7.5 13.5h-5v-11H11L13.5 5v2.5M5 2.5V6h5V2.5M12 10v5M9.5 12.5h5"/>"#,
            ),
            Self::Eye => (
                "icons/eye.svg",
                r#"<path d="M1.5 8C3.5 4.8 5.7 3.5 8 3.5S12.5 4.8 14.5 8C12.5 11.2 10.3 12.5 8 12.5S3.5 11.2 1.5 8Z"/><circle cx="8" cy="8" r="2"/>"#,
            ),
            Self::EyeOff => (
                "icons/eye-off.svg",
                r#"<path d="M1.5 8C3.5 4.8 5.7 3.5 8 3.5S12.5 4.8 14.5 8C12.5 11.2 10.3 12.5 8 12.5S3.5 11.2 1.5 8ZM2.5 2.5l11 11"/>"#,
            ),
            Self::Lock => (
                "icons/lock.svg",
                r#"<rect x="3.5" y="7" width="9" height="7" rx="1"/><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2"/>"#,
            ),
            Self::Unlock => (
                "icons/unlock.svg",
                r#"<rect x="3.5" y="7" width="9" height="7" rx="1"/><path d="M5.5 7V5a2.5 2.5 0 0 1 4.8-1"/>"#,
            ),
            Self::Duplicate => (
                "icons/duplicate.svg",
                r#"<path d="M6 6h7.5v7.5H6ZM10 3.5V2.5H2.5V10h1"/>"#,
            ),
            Self::Window => (
                "icons/window.svg",
                r#"<path d="M13.5 8.500V3.500a1 1 0 0 0-1-1h-9a1 1 0 0 0-1 1v8a1 1 0 0 0 1 1H7M2.500 5.500h11M11.500 10v4.500M9.250 12.250h4.500"/>"#,
            ),
            Self::ToWindow => (
                "icons/to-window.svg",
                r#"<path d="M8 2.500h4.500a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H8M2 8h7.500M7 5.500 9.500 8 7 10.500"/>"#,
            ),
            Self::Copy => (
                "icons/copy.svg",
                r#"<path d="M5.5 5.5h8v8h-8Z"/><path d="M3.5 10.5h-1v-8h8v1"/><path d="M7.5 8.2h4M7.5 10.8h4"/>"#,
            ),
            Self::Cut => (
                "icons/cut.svg",
                r#"<circle cx="4.3" cy="12" r="1.8"/><circle cx="11.7" cy="12" r="1.8"/><path d="M5.3 10.5 11.5 2M10.7 10.5 4.5 2"/>"#,
            ),
            Self::Paste => (
                "icons/paste.svg",
                r#"<path d="M5.5 3.5h-2v10.500h9v-10.500h-2"/><path d="M5.500 2h5v3h-5Z"/><path d="M8 7.500v4M6.200 9.800 8 11.500l1.800-1.700"/>"#,
            ),
            Self::ToFront => (
                "icons/to-front.svg",
                r#"<path d="M3 2.5h10M8 14V5.5M4.5 9 8 5.5 11.5 9"/>"#,
            ),
            Self::ToBack => (
                "icons/to-back.svg",
                r#"<path d="M3 13.5h10M8 2v8.5M4.5 7 8 10.5 11.5 7"/>"#,
            ),
            Self::Group => (
                "icons/group.svg",
                r#"<path d="M2 4.5V2h2.5M11.5 2H14v2.5M14 11.5V14h-2.5M4.5 14H2v-2.5"/><path d="M5 5h4v4H5ZM9 7h2v4H7V9"/>"#,
            ),
            Self::Ungroup => (
                "icons/ungroup.svg",
                r#"<path d="M2 2h5.5v5.5H2ZM8.5 8.5H14V14H8.5Z"/>"#,
            ),
            Self::Page => (
                "icons/page.svg",
                r#"<path d="M3.5 1.5h6l3 3v10h-9ZM9.5 1.5v3h3"/>"#,
            ),
            Self::ArrowUp => ("icons/arrow-up.svg", r#"<path d="M8 13V3M4 7l4-4 4 4"/>"#),
            Self::ArrowDown => ("icons/arrow-down.svg", r#"<path d="M8 3v10M4 9l4 4 4-4"/>"#),
            Self::Play => (
                "icons/play.svg",
                r#"<path d="M4.5 3 12.5 8 4.5 13Z" fill="black"/>"#,
            ),
            Self::Pause => (
                "icons/pause.svg",
                r#"<path d="M5.5 3.5v9M10.5 3.5v9" stroke-width="2.2"/>"#,
            ),
            Self::Plus => ("icons/plus.svg", r#"<path d="M8 3v10M3 8h10"/>"#),
            Self::Minus => ("icons/minus.svg", r#"<path d="M3 8h10"/>"#),
            Self::Trash => (
                "icons/trash.svg",
                r#"<path d="M3 4.5h10M6 4.5V3h4v1.5M4.5 4.5l.7 9h5.6l.7-9M6.8 7v4M9.2 7v4"/>"#,
            ),
            Self::FilePlus => (
                "icons/file-plus.svg",
                r#"<path d="M4 1.5h5L12.5 5v9.5H4ZM9 1.5V5h3.5M8.2 8v4M6.2 10h4"/>"#,
            ),
            Self::FolderOpen => (
                "icons/folder-open.svg",
                r#"<path d="M1.5 12.5V3.5h4L7 5h5.5v2M1.5 12.5l2-5.5h11l-2 5.5Z"/>"#,
            ),
            Self::Shapes => (
                "icons/shapes.svg",
                r#"<rect x="2" y="2.5" width="5" height="5"/><circle cx="11.5" cy="5" r="2.7"/><path d="M8 9.5 11.5 14h-7Z"/>"#,
            ),
            Self::ChevronLeft => (
                "icons/chevron-left.svg",
                r#"<path d="M10 3.5 5.5 8 10 12.5"/>"#,
            ),
            Self::ChevronRight => (
                "icons/chevron-right.svg",
                r#"<path d="M6 3.5 10.5 8 6 12.5"/>"#,
            ),
            Self::Settings => (
                "icons/settings.svg",
                r#"<path d="M2 5h6M12 5h2M2 11h2M8 11h6"/><circle cx="10" cy="5" r="2"/><circle cx="6" cy="11" r="2"/>"#,
            ),
            Self::PanelLeft => (
                "icons/panel-left.svg",
                r#"<rect x="2" y="3" width="12" height="10" rx="1.500"/><path d="M6.500 3v10"/>"#,
            ),
            Self::PanelRight => (
                "icons/panel-right.svg",
                r#"<rect x="2" y="3" width="12" height="10" rx="1.500"/><path d="M9.500 3v10"/>"#,
            ),
            Self::PanelBottom => (
                "icons/panel-bottom.svg",
                r#"<rect x="2" y="3" width="12" height="10" rx="1.500"/><path d="M2 9h12"/>"#,
            ),
            Self::BarSide => (
                "icons/bar-side.svg",
                r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><path d="M5.5 2.5v11M3 5h1M3 7.500h1"/>"#,
            ),
            Self::BarTop => (
                "icons/bar-top.svg",
                r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><path d="M1.5 6h13M6 2.500v3.500M10 2.500v3.500"/>"#,
            ),
            Self::Close => ("icons/close.svg", r#"<path d="M4 4 12 12M12 4 4 12"/>"#),
            Self::ChevronDown => ("icons/chevron-down.svg", r#"<path d="M4 6 8 10 12 6"/>"#),
            Self::FoldAll => (
                "icons/fold-all.svg",
                r#"<path d="M4 2.500 8 6.500 12 2.500M4 13.500 8 9.500 12 13.500"/>"#,
            ),
            Self::UnfoldAll => (
                "icons/unfold-all.svg",
                r#"<path d="M4 6 8 2 12 6M4 10 8 14 12 10"/>"#,
            ),
            Self::ChevronUp => ("icons/chevron-up.svg", r#"<path d="M4 10 8 6 12 10"/>"#),
            Self::KeyFull => (
                "icons/key-full.svg",
                r#"<path d="M8 1.5 14.5 8 8 14.5 1.5 8Z" fill="black"/>"#,
            ),
            Self::KeyEmpty => (
                "icons/key-empty.svg",
                r#"<path d="M8 1.5 14.5 8 8 14.5 1.5 8Z"/>"#,
            ),
            Self::Key => (
                "icons/key.svg",
                r#"<path d="M8 2.5 13.5 8 8 13.5 2.5 8Z"/><circle cx="8" cy="8" r="1" fill="black"/>"#,
            ),
            Self::KeyOff => (
                "icons/key-off.svg",
                r#"<path d="M8 2.5 13.5 8 8 13.5 2.5 8ZM2.5 2.5l11 11"/>"#,
            ),
            Self::SequenceAdd => (
                "icons/sequence-add.svg",
                r#"<path d="M2 4.5h9M2 8h6M2 11.5h4M11.5 8.5v5M9 11h5"/>"#,
            ),
            Self::SequenceRemove => (
                "icons/sequence-remove.svg",
                r#"<path d="M2 4.5h9M2 8h6M2 11.5h4M9 11h5"/>"#,
            ),
            Self::Pencil => (
                "icons/pencil.svg",
                r#"<path d="M3 13l.6-3L11 2.6a1.4 1.4 0 0 1 2 2L5.6 12ZM9.8 3.8l2 2"/>"#,
            ),
            Self::PointerHover => (
                "icons/pointer-hover.svg",
                r#"<path d="M2.5 2 10 5.5 6.9 6.6 5.8 9.7Z"/><circle cx="11" cy="11" r="3" stroke-dasharray="1.6 1.6"/>"#,
            ),
            Self::PointerClick => (
                "icons/pointer-click.svg",
                r#"<path d="M6 6 14 9.7 10.6 10.9 9.4 14.3Z"/><path d="M5 2.2v1.6M2.2 5h1.6M2.9 2.9 4 4"/>"#,
            ),
            Self::Import => (
                "icons/import.svg",
                r#"<path d="M8 2.5V10M5 7l3 3 3-3M2.5 10.5v3h11v-3"/>"#,
            ),
            Self::Export => (
                "icons/export.svg",
                r#"<path d="M8 10V2.5M5 5.500l3-3 3 3M2.5 10.5v3h11v-3"/>"#,
            ),
            Self::Check => ("icons/check.svg", r#"<path d="M3 8.5 6.5 12 13 4.5"/>"#),
            Self::Sun => (
                "icons/sun.svg",
                r#"<circle cx="8" cy="8" r="2.8"/><path d="M8 1.5v1.7M8 12.8v1.7M1.5 8h1.7M12.8 8h1.7M3.4 3.4l1.2 1.2M11.4 11.4l1.2 1.2M3.4 12.6l1.2-1.2M11.4 4.6l1.2-1.2"/>"#,
            ),
            Self::Moon => (
                "icons/moon.svg",
                r#"<path d="M13 9.6A5.5 5.5 0 1 1 6.4 3 4.4 4.4 0 0 0 13 9.6Z"/>"#,
            ),
            Self::Timeline => (
                "icons/timeline.svg",
                r#"<path d="M2.5 2.5v11h11M5 10.8C8 10.8 8.5 5 13 4.8"/>"#,
            ),
            Self::Reset => (
                "icons/reset.svg",
                r#"<path d="M2.8 8A5.2 5.2 0 1 0 4.4 4.3M4.5 1.5v3h-3"/>"#,
            ),
            Self::FillNone => (
                "icons/fill-none.svg",
                r#"<circle cx="8" cy="8" r="5.5"/><path d="M4.1 11.9l7.8-7.8"/>"#,
            ),
            Self::FillAdd => (
                "icons/fill-add.svg",
                r#"<path d="M8 2C10.5 5.4 12 7.5 12 9.8a4 4 0 0 1-8 0C4 7.5 5.5 5.4 8 2Z"/>"#,
            ),
            Self::ToggleOn => (
                "icons/toggle-on.svg",
                r#"<rect x="2.5" y="2.5" width="11" height="11" rx="2"/><path d="M5 8.3 7.2 10.5 11 5.8"/>"#,
            ),
            Self::ToggleOff => (
                "icons/toggle-off.svg",
                r#"<rect x="2.5" y="2.5" width="11" height="11" rx="2"/>"#,
            ),
            Self::ZoomIn => (
                "icons/zoom-in.svg",
                r#"<circle cx="7" cy="7" r="4.5"/><path d="M10.3 10.3 14 14M7 5v4M5 7h4"/>"#,
            ),
            Self::Search => (
                "icons/search.svg",
                r#"<circle cx="7" cy="7" r="4.5"/><path d="M10.3 10.3 14 14"/>"#,
            ),
            Self::ZoomOut => (
                "icons/zoom-out.svg",
                r#"<circle cx="7" cy="7" r="4.5"/><path d="M10.3 10.3 14 14M5 7h4"/>"#,
            ),
            Self::ZoomFit => (
                "icons/zoom-fit.svg",
                r#"<path d="M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10"/>"#,
            ),
            Self::FillSolid => (
                "icons/fill-solid.svg",
                r##"<rect x="2.5" y="2.5" width="11" height="11" rx="2" fill="#000" stroke="none"/>"##,
            ),
            Self::GradientLinear => (
                "icons/gradient-linear.svg",
                r##"<rect x="2.5" y="2.5" width="11" height="11" rx="2"/><path d="M3 3h3v10H3Z" fill="#000" stroke="none"/><path d="M6 3h3v10H6Z" fill="#000" stroke="none" opacity="0.55"/><path d="M9 3h2v10H9Z" fill="#000" stroke="none" opacity="0.25"/>"##,
            ),
            Self::GradientRadial => (
                "icons/gradient-radial.svg",
                r##"<circle cx="8" cy="8" r="5.5"/><circle cx="8" cy="8" r="4" fill="#000" stroke="none" opacity="0.35"/><circle cx="8" cy="8" r="2" fill="#000" stroke="none"/>"##,
            ),
            Self::GradientAngular => (
                "icons/gradient-angular.svg",
                r##"<circle cx="8" cy="8" r="5.5"/><path d="M8 8V2.5A5.5 5.5 0 0 1 13.5 8Z" fill="#000" stroke="none"/><path d="M8 8h5.5A5.5 5.5 0 0 1 8 13.5Z" fill="#000" stroke="none" opacity="0.4"/>"##,
            ),
            Self::GradientFree => (
                "icons/gradient-free.svg",
                r##"<rect x="2.5" y="2.5" width="11" height="11" rx="2"/><circle cx="6" cy="6" r="1.6" fill="#000" stroke="none"/><circle cx="11" cy="7.5" r="1.3" fill="#000" stroke="none" opacity="0.6"/><circle cx="7" cy="11" r="1.3" fill="#000" stroke="none" opacity="0.4"/>"##,
            ),
            Self::LayersLeft => (
                "icons/layers-left.svg",
                r##"<path d="M2.5 2v12M5 4h8v3H5ZM5 9.5h5v3H5Z"/>"##,
            ),
            Self::LayersCenterX => (
                "icons/layers-center-x.svg",
                r##"<path d="M8 2v2M8 7v2.5M8 12.5v1.5M4 4h8v3H4ZM5.5 9.5h5v3h-5Z"/>"##,
            ),
            Self::LayersRight => (
                "icons/layers-right.svg",
                r##"<path d="M13.5 2v12M3 4h8v3H3ZM6 9.5h5v3H6Z"/>"##,
            ),
            Self::LayersTop => (
                "icons/layers-top.svg",
                r##"<path d="M2 2.5h12M4 5v8h3V5ZM9.5 5v5h3V5Z"/>"##,
            ),
            Self::LayersCenterY => (
                "icons/layers-center-y.svg",
                r##"<path d="M2 8h2M7 8h2.5M12.5 8h1.5M4 4v8h3V4ZM9.5 5.5v5h3v-5Z"/>"##,
            ),
            Self::LayersBottom => (
                "icons/layers-bottom.svg",
                r##"<path d="M2 13.5h12M4 3v8h3V3ZM9.5 6v5h3V6Z"/>"##,
            ),
            Self::LineRow => (
                "icons/line-row.svg",
                r##"<path d="M1.5 5.5h3v5h-3ZM6.5 5.5h3v5h-3ZM11.5 5.5h3v5h-3Z"/>"##,
            ),
            Self::LineColumn => (
                "icons/line-column.svg",
                r##"<path d="M5.5 1.5h5v3h-5ZM5.5 6.5h5v3h-5ZM5.5 11.5h5v3h-5Z"/>"##,
            ),
            Self::SpreadX => (
                "icons/spread-x.svg",
                r##"<path d="M2 2v12M14 2v12M6.5 4.5h3v7h-3Z"/>"##,
            ),
            Self::DropShadow => (
                "icons/drop-shadow.svg",
                r#"<path d="M2.5 2.5h8v8h-8Z"/><path d="M13.5 5.500v8h-8" stroke-width="2.4"/>"#,
            ),
            Self::InnerShadow => (
                "icons/inner-shadow.svg",
                r#"<path d="M2.5 2.5h11v11h-11Z"/><path d="M5.500 11.500v-6h6" stroke-width="2.4"/>"#,
            ),
            Self::LayerBlur => (
                "icons/layer-blur.svg",
                r#"<circle cx="8" cy="8" r="2.5"/><circle cx="8" cy="8" r="5.8" stroke-dasharray="1.2 2.4"/>"#,
            ),
            Self::BackgroundBlur => (
                "icons/background-blur.svg",
                r#"<path d="M6 6h7.500v7.500h-7.500Z"/><path d="M2.500 9.500v-7h7" stroke-dasharray="1.2 2.2"/>"#,
            ),
            Self::SpreadY => (
                "icons/spread-y.svg",
                r##"<path d="M2 2h12M2 14h12M4.5 6.5h7v3h-7Z"/>"##,
            ),
            Self::Tiles => (
                "icons/tiles.svg",
                r#"<path d="M2.500 2.500h4v4h-4ZM9.500 2.500h4v4h-4ZM2.500 9.500h4v4h-4ZM9.500 9.500h4v4h-4Z"/>"#,
            ),
            Self::Interface => (
                "icons/interface.svg",
                r#"<path d="M2.500 3h11v10h-11ZM2.500 6h11M6 6v7"/>"#,
            ),
            Self::Palette => (
                "icons/palette.svg",
                r#"<path d="M8 2a6 6 0 1 0 0 12c1.2 0 1.6-.8 1.2-1.700-.5-1.200.2-2.300 1.500-2.300H12a2 2 0 0 0 2-2C14 4.500 11.300 2 8 2Z"/><path d="M5 6.500v.01M7.500 4.700v.01M10.500 5.500v.01M4.700 9.500v.01" stroke-width="1.800"/>"#,
            ),
            Self::Roller => (
                "icons/roller.svg",
                r#"<path d="M3 2.500h8.500v4H3ZM11.500 4.500H14v4H7.500v2M6.300 10.500h2.400v3.500H6.300Z"/>"#,
            ),
            Self::Curve => (
                "icons/curve.svg",
                r#"<path d="M2.500 13.500C8 13.500 8 2.500 13.500 2.500"/><path d="M2.500 2.500v11h11" stroke-dasharray="1.2 2"/>"#,
            ),
            Self::Map => (
                "icons/map.svg",
                r#"<path d="M2.500 3h11v10h-11Z"/><path d="M7 6h4.500v4H7Z"/>"#,
            ),
            Self::History => (
                "icons/history.svg",
                r#"<path d="M2.700 6A5.600 5.600 0 1 1 2.400 9M2.500 2.800V6h3.200M8 5v3.300l2.200 1.300"/>"#,
            ),
            Self::Panels => (
                "icons/panels.svg",
                r#"<path d="M2.500 2.500h7v7h-7ZM6.500 12v1.500h7v-7H12M2.500 5h7"/>"#,
            ),
            Self::Tidy => (
                "icons/tidy.svg",
                r#"<path d="M2.500 2.500h3.500v4H2.500ZM2.500 9.500h3.500v4H2.500ZM10 2.500h3.500v4H10ZM10 9.500h3.500v4H10Z"/>"#,
            ),
            Self::Corner => (
                "icons/corner.svg",
                r#"<path d="M3 13.500V8a5 5 0 0 1 5-5h5.500"/>"#,
            ),
            Self::KeepMine => (
                "icons/keep-mine.svg",
                r#"<path d="M8 2.200l1.700 3.600 3.900.5-2.900 2.700.8 3.900L8 11l-3.500 1.900.8-3.900L2.400 6.300l3.900-.5Z"/>"#,
            ),
            Self::Link => (
                "icons/link.svg",
                r#"<path d="M6.5 4.5H5a3.5 3.5 0 0 0 0 7h1.5M9.5 4.5H11a3.5 3.5 0 0 1 0 7H9.5M5.5 8h5"/>"#,
            ),
            Self::Unlink => (
                "icons/unlink.svg",
                r#"<path d="M5.5 4.5H5a3.5 3.5 0 0 0 0 7h.5M10.5 4.5h.5a3.5 3.5 0 0 1 0 7h-.5"/>"#,
            ),
            Self::TurnLeft => (
                "icons/turn-left.svg",
                r#"<path d="M3.1 6.2a5.2 5.2 0 1 1-.3 2.6M2.8 3v3.4h3.4"/>"#,
            ),
            Self::TurnRight => (
                "icons/turn-right.svg",
                r#"<path d="M12.9 6.2a5.2 5.2 0 1 0 .3 2.6M13.2 3v3.4H9.8"/>"#,
            ),
            Self::RouteFaces => (
                "icons/route-faces.svg",
                r#"<path d="M2.5 13C2.5 7 6 4.5 12.5 4.5M9.5 1.5l3.5 3-3.5 3"/>"#,
            ),
            Self::RouteStraight => (
                "icons/route-straight.svg",
                r#"<path d="M4.8 11.2l6.4-6.4M1.8 11.2h3v3h-3zM11.2 1.8h3v3h-3z"/>"#,
            ),
            Self::AlignLeft => (
                "icons/align-left.svg",
                r#"<path d="M2.5 3.5h11M2.5 6.5h7M2.5 9.5h11M2.5 12.5h7"/>"#,
            ),
            Self::AlignCenter => (
                "icons/align-center.svg",
                r#"<path d="M2.5 3.5h11M4.5 6.5h7M2.5 9.5h11M4.5 12.5h7"/>"#,
            ),
            Self::AlignRight => (
                "icons/align-right.svg",
                r#"<path d="M2.5 3.5h11M6.5 6.5h7M2.5 9.5h11M6.5 12.5h7"/>"#,
            ),
            Self::AlignJustify => (
                "icons/align-justify.svg",
                r#"<path d="M2.5 3.5h11M2.5 6.5h11M2.5 9.5h11M2.5 12.5h6"/>"#,
            ),
            Self::AutoWidth => (
                "icons/auto-width.svg",
                r#"<path d="M5.5 2.5h5M8 2.5v5.5M2 12h12M4 10.3 2 12l2 1.7M12 10.3l2 1.7-2 1.7"/>"#,
            ),
            Self::AutoHeight => (
                "icons/auto-height.svg",
                r#"<path d="M2.5 3h6M5.5 3v6M12 2v12M10.3 4 12 2l1.7 2M10.3 12l1.7 2 1.7-2"/>"#,
            ),
            Self::FixedSize => (
                "icons/fixed-size.svg",
                r#"<rect x="2.5" y="2.5" width="11" height="11" rx="1"/><path d="M5.5 5.5h5M8 5.5v5"/>"#,
            ),
            Self::ImageFill => (
                "icons/image-fill.svg",
                r#"<rect x="2" y="3" width="12" height="10" rx="1"/><path d="M2 11l3.5-3.5 3 3 2-2L14 12"/><circle cx="10.5" cy="6" r="1"/>"#,
            ),
            Self::ImageFit => (
                "icons/image-fit.svg",
                r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1" stroke-dasharray="1.6 1.6"/><rect x="4.5" y="5" width="7" height="6"/>"#,
            ),
            Self::ImageStretch => (
                "icons/image-stretch.svg",
                r#"<rect x="5" y="5" width="6" height="6"/><path d="M1.5 8H4M2.8 6.7 1.5 8l1.3 1.3M14.5 8H12M13.2 6.7 14.5 8l-1.3 1.3M8 1.5V4M6.7 2.8 8 1.5l1.3 1.3M8 14.5V12M6.7 13.2 8 14.5l1.3-1.3"/>"#,
            ),
            Self::OriginalSize => (
                "icons/original-size.svg",
                r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1"/><path d="M4.5 6.5 6 5.5v5M10 6.5l1.5-1v5M8 7v.1M8 9.5v.1"/>"#,
            ),
            Self::Component => (
                "icons/component.svg",
                r#"<path d="M8 1.8 10.4 4.2 8 6.6 5.6 4.2ZM8 9.4l2.4 2.4L8 14.2l-2.4-2.4ZM4.2 5.6l2.4 2.4-2.4 2.4L1.8 8ZM11.8 5.6 14.2 8l-2.4 2.4L9.4 8Z"/>"#,
            ),
            Self::Instance => (
                "icons/instance.svg",
                r#"<path d="M8 2.2 13.8 8 8 13.8 2.2 8Z"/>"#,
            ),
            Self::InstanceAdd => (
                "icons/instance-add.svg",
                r#"<path d="M6.5 2 11 6.5 6.5 11 2 6.5Z"/><path d="M12.5 9.5v5M10 12h5"/>"#,
            ),
            Self::VariantAdd => (
                "icons/variant-add.svg",
                r#"<rect x="1.5" y="2.5" width="9" height="6" rx="1" stroke-dasharray="1.6 1.6"/><path d="M4 6l2-2 2 2-2 2Z"/><path d="M12.5 9.5v5M10 12h5"/>"#,
            ),
            Self::GoToMain => (
                "icons/go-to-main.svg",
                r#"<path d="M5 2 8 5 5 8 2 5Z"/><path d="M8.5 11.5h5M11 9l2.5 2.5L11 14"/>"#,
            ),
            Self::Detach => (
                "icons/detach.svg",
                r#"<path d="M6.5 2 11 6.5 6.5 11 2 6.5Z" stroke-dasharray="1.6 1.6"/><path d="M10.5 10.5l4 4M14.5 10.5l-4 4"/>"#,
            ),
            Self::AutoLayout => (
                "icons/auto-layout.svg",
                r#"<rect x="1.5" y="3.5" width="13" height="9" rx="1.5"/><rect x="4" y="6" width="3" height="4"/><rect x="9" y="6" width="3" height="4"/>"#,
            ),
            Self::FontCatalog => (
                "icons/font-catalog.svg",
                r#"<path d="M1.5 12.5 4.2 4l2.7 8.5M2.4 9.8h3.6"/><circle cx="10.8" cy="9" r="2.4"/><path d="M12.6 10.8 14.5 12.7"/>"#,
            ),
            Self::InsertImage => (
                "icons/insert-image.svg",
                r#"<rect x="1.5" y="4" width="10" height="9" rx="1"/><path d="M1.5 11l3-3 3 3 1.5-1.5 2.5 2.5M13 1.5v4M11 3.5h4"/>"#,
            ),
        }
    }

    /// The complete SVG document of the icon.
    pub fn svg(self) -> String {
        format!(
            concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" "#,
                r#"stroke="black" stroke-width="1.4" stroke-linecap="round" "#,
                r#"stroke-linejoin="round">{}</svg>"#
            ),
            self.body()
        )
    }

    /// The icon stored at an asset path.
    pub fn from_path(path: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|icon| icon.path() == path)
    }
}

/// Serves the embedded icons and the themed drawings to the interface.
#[cfg(windows)]
pub struct Assets;

#[cfg(windows)]
impl designer_ui::AssetSource for Assets {
    fn load(&self, path: &str) -> designer_ui::Result<Option<Cow<'static, [u8]>>> {
        if let Some(drawing) = crate::brand::from_path(path) {
            return Ok(Some(Cow::Owned(drawing.into_bytes())));
        }
        Ok(Icon::from_path(path).map(|icon| Cow::Owned(icon.svg().into_bytes())))
    }

    fn list(&self, path: &str) -> designer_ui::Result<Vec<designer_ui::SharedString>> {
        Ok(Icon::ALL
            .into_iter()
            .map(Icon::path)
            .filter(|icon| icon.starts_with(path))
            .map(Into::into)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_a_unique_path_and_a_well_formed_drawing() {
        let mut paths = std::collections::HashSet::new();
        for icon in Icon::ALL {
            assert!(paths.insert(icon.path()), "{icon:?} repeats a path");
            assert!(icon.path().starts_with("icons/") && icon.path().ends_with(".svg"));
            assert_eq!(Icon::from_path(icon.path()), Some(icon));
            let svg = icon.svg();
            assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"));
            // Each element is self-closing, so tags must balance trivially.
            let body = icon.body();
            assert_eq!(
                body.matches('<').count(),
                body.matches("/>").count(),
                "{icon:?} has an unclosed element"
            );
            assert_eq!(body.matches('"').count() % 2, 0, "{icon:?} quotes");
        }
        assert_eq!(Icon::from_path("icons/missing.svg"), None);
    }
}
