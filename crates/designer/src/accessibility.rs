//! Pure screen-reader tree construction. Control rectangles are intentionally omitted.
use crate::strings::{self, Dialog, NarrowPanel, Screen, Tool};
use accesskit::{
    Action as A11yAction, Node as A11yNode, NodeId as A11yNodeId, Rect as A11yRect,
    Role as A11yRole, TreeId, TreeInfo, TreeUpdate,
};
use designer_core::{Node, NodeId, Page, SharedNode};
use designer_engine::{
    language::Language,
    preferences::{Accent, Interface, PanelKind},
};
pub(crate) const A11Y_NAV_GROUP: u64 = 100;
pub(crate) const A11Y_CONTENT_GROUP: u64 = 101;
pub(crate) const A11Y_STATUS_NODE: u64 = 102;
pub(crate) const A11Y_LAYER_LIST: u64 = 103;
pub(crate) const A11Y_TOOLBAR_GROUP: u64 = 104;
/// Stable identity of the list of open projects.
pub(crate) const A11Y_PROJECTS: u64 = 105;
/// Opens a new project beside the others.
pub(crate) const A11Y_PROJECT_ADD: u64 = 106;
pub(crate) const A11Y_NAV_BASE: u64 = 1_000;
pub(crate) const A11Y_TOOL_BASE: u64 = 2_000;
pub(crate) const A11Y_LAYER_BASE: u64 = 1 << 32;
/// Stable time identity.
pub(crate) const A11Y_TIME: u64 = 120;

/// Stable canvas identity.
pub(crate) const A11Y_CANVAS: u64 = 121;

/// Stable panels identity.
pub(crate) const A11Y_PANELS: u64 = 140;

/// Stable states identity.
pub(crate) const A11Y_STATES: u64 = 150;

/// Stable import summary identity.
pub(crate) const A11Y_IMPORT_SUMMARY: u64 = 160;

/// Stable undo identity.
pub(crate) const A11Y_UNDO: u64 = 3001;

/// Stable redo identity.
pub(crate) const A11Y_REDO: u64 = 3002;

/// Stable delete identity.
pub(crate) const A11Y_DELETE: u64 = 3003;

/// Stable zoom control identities.
pub(crate) const A11Y_ZOOM_OUT: u64 = 3004;
/// Shows the zoom and resets it to 100%.
pub(crate) const A11Y_ZOOM_RESET: u64 = 3005;
/// Zooms in.
pub(crate) const A11Y_ZOOM_IN: u64 = 3006;
/// Fits the content.
pub(crate) const A11Y_ZOOM_FIT: u64 = 3007;

/// Stable new identity.
pub(crate) const A11Y_NEW: u64 = 3010;

/// Stable open identity.
pub(crate) const A11Y_OPEN: u64 = 3011;

/// Stable save as identity.
pub(crate) const A11Y_SAVE_AS: u64 = 3012;

/// Stable sample identity.
pub(crate) const A11Y_SAMPLE: u64 = 3013;

/// Stable timeline identity.
pub(crate) const A11Y_TIMELINE: u64 = 3020;

/// Identity of the first floating panel; the others follow.
pub(crate) const A11Y_PIECE_BASE: u64 = 3600;

/// The tabs of the panels at the sides.
pub(crate) const A11Y_TABS: u64 = 3619;
/// Identity of the first of those tabs, in [`PanelKind::LISTED`] order.
pub(crate) const A11Y_TAB_BASE: u64 = 3620;

/// Folds or unfolds the whole layer tree.
pub(crate) const A11Y_FOLD_ALL: u64 = 3023;

/// Finds layers by their name.
pub(crate) const A11Y_LAYER_SEARCH: u64 = 3024;
/// Shows only a kind of layer, in [`crate::layers::Kind::ALL`] order.
pub(crate) const A11Y_LAYER_KIND_BASE: u64 = 3025;
/// Last of them.
pub(crate) const A11Y_LAYER_KIND_LAST: u64 = 3029;

/// Stable play identity.
pub(crate) const A11Y_PLAY: u64 = 3021;

/// Stable hover identity.
pub(crate) const A11Y_HOVER: u64 = 3030;

/// Stable click identity.
pub(crate) const A11Y_CLICK: u64 = 3031;

/// Stable remove state identity.
pub(crate) const A11Y_REMOVE_STATE: u64 = 3032;

/// Stable import pick identity.
pub(crate) const A11Y_IMPORT_PICK: u64 = 3040;

/// Stable import apply identity.
pub(crate) const A11Y_IMPORT_APPLY: u64 = 3041;

/// Opens the export window.
pub(crate) const A11Y_EXPORT: u64 = 3042;

/// Makes the files.
pub(crate) const A11Y_EXPORT_GO: u64 = 3043;

/// What there is to export.
pub(crate) const A11Y_EXPORT_SUMMARY: u64 = 3044;

/// First of the choices of the export window; the others follow.
pub(crate) const A11Y_EXPORT_BASE: u64 = 3580;
/// Last of them.
pub(crate) const A11Y_EXPORT_LAST: u64 = 3599;

/// Picture or animation, and then the choices of the animation.
pub(crate) const A11Y_FILM_BASE: u64 = 3520;
/// Last of them.
pub(crate) const A11Y_FILM_LAST: u64 = 3549;

/// Stable identity of the first language; the others follow.
pub(crate) const A11Y_LANGUAGE_BASE: u64 = 3051;
/// Identity of the last language.
pub(crate) const A11Y_LANGUAGE_LAST: u64 = A11Y_LANGUAGE_BASE + Language::ALL.len() as u64 - 1;

/// Stable theme identity.
pub(crate) const A11Y_THEME: u64 = 3050;

/// Saves the document.
pub(crate) const A11Y_SAVE: u64 = 3014;

/// Opens the documents window.
pub(crate) const A11Y_DOCUMENTS: u64 = 3060;
/// Opens the settings window.
pub(crate) const A11Y_SETTINGS: u64 = 3061;
/// Closes the floating window.
pub(crate) const A11Y_CLOSE: u64 = 3062;
/// Opens the import window.
pub(crate) const A11Y_IMPORT: u64 = 3063;
/// Themes, in [`Accent::ALL`] order.
pub(crate) const A11Y_ACCENT_BASE: u64 = 3070;
/// Identity of the first arrangement of the interface in the settings window.
pub(crate) const A11Y_INTERFACE_BASE: u64 = 3560;
/// Tasks that start a document, in [`Screen::ALL`] order.
pub(crate) const A11Y_TASK_BASE: u64 = 3090;
/// Recent documents, most recent first.
pub(crate) const A11Y_RECENT_BASE: u64 = 3200;
/// Opens another window.
pub(crate) const A11Y_WORKSPACE_NEW: u64 = 3299;
/// Workspaces, in the order of their cards.
pub(crate) const A11Y_WORKSPACE_BASE: u64 = 3300;
/// Most workspaces a screen reader is told about.
pub(crate) const MAX_WORKSPACES: usize = 200;

/// Stable panel base identity.
pub(crate) const A11Y_PANEL_BASE: u64 = 3100;

/// Stable panel last identity.
pub(crate) const A11Y_PANEL_LAST: u64 = 3102;

/// Stable property base identity.
pub(crate) const A11Y_PROPERTY_BASE: u64 = 4000;

/// Stable property extra identity.
pub(crate) const A11Y_PROPERTY_EXTRA: u64 = 4020;
pub(crate) const A11Y_EDIT_BASE: u64 = 5000;
pub(crate) const A11Y_RESET_BASE: u64 = 5100;
pub(crate) const A11Y_NO_FILL: u64 = 5200;
pub(crate) const A11Y_STROKE: u64 = 5201;
/// Inspector choices (text alignment, text box, image scale), in
/// [`crate::inspector::Choice::all`] order.
pub(crate) const A11Y_CHOICE_BASE: u64 = 5210;
/// Restore an image to its pixel size.
pub(crate) const A11Y_ORIGINAL_SIZE: u64 = 5300;
/// Add or remove a frame's auto layout.
pub(crate) const A11Y_AUTO_LAYOUT: u64 = 5301;
/// Keep the proportions of layers when they change size.
pub(crate) const A11Y_PROPORTIONAL: u64 = 5302;
pub(crate) const A11Y_LAYER_CONTROL_BASE: u64 = 1 << 48;

/// Open projects, by their identity.
pub(crate) const A11Y_PROJECT_BASE: u64 = 1 << 56;
/// The buttons that close them.
pub(crate) const A11Y_PROJECT_CLOSE_BASE: u64 = 1 << 57;

/// Prototype identity range.
pub(crate) const A11Y_STATE_BASE: u64 = 1u64 << 63;

/// The interface state the screen-reader tree is derived from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct A11ySnapshot<'a> {
    pub(crate) screen: Screen,
    /// The window over the workspace, which hides everything behind it.
    pub(crate) dialog: Option<Dialog>,
    /// Whether that window can be closed: there is something behind it.
    pub(crate) can_close: bool,
    pub(crate) accent: Accent,
    /// How the interface is arranged.
    pub(crate) interface: Interface,
    /// Names of the recent documents.
    pub(crate) recent: Vec<String>,
    /// The workspaces and what they have, while they are offered.
    pub(crate) workspaces: Vec<String>,
    /// The open projects: identity, name with its state, and whether it is
    /// the one shown.
    pub(crate) projects: Vec<(u64, String, bool)>,
    pub(crate) tool: Tool,
    pub(crate) selection: Option<NodeId>,
    /// The other selected layers.
    pub(crate) others: Vec<NodeId>,
    /// Layers whose content is hidden in the tree.
    pub(crate) folded: std::collections::HashSet<NodeId>,
    /// What the tree is asked to show, and how it was typed.
    pub(crate) filter: crate::layers::Filter,
    pub(crate) search: String,
    pub(crate) page: Option<&'a Page>,
    pub(crate) can_undo: bool,
    pub(crate) can_redo: bool,
    pub(crate) status: Option<String>,
    pub(crate) title: String,
    pub(crate) bounds: A11yRect,
    pub(crate) focus: A11yNodeId,
    pub(crate) dark: bool,
    /// Layers keep their proportions when they change size.
    pub(crate) proportional: bool,
    /// The panels of this mode, and whether each one is open.
    pub(crate) pieces: Vec<(PanelKind, bool)>,
    /// The tabs of the panels, and whether each is the one shown.
    pub(crate) tabs: Vec<(PanelKind, bool)>,
    pub(crate) timeline_state: Option<(
        crate::timeline::Channel,
        Option<designer_core::SequenceId>,
        designer_core::Easing,
    )>,
    pub(crate) playing: bool,
    pub(crate) time_ms: u32,
    pub(crate) can_play: bool,
    pub(crate) narrow: bool,
    pub(crate) panel: NarrowPanel,
    pub(crate) prototype_state: designer_core::PrototypeStateId,
    pub(crate) can_import: bool,
    pub(crate) import_summary: String,
    /// The export window, when it is open.
    pub(crate) export: Option<ExportTold>,
    /// Canvas zoom, where 1.0 is 100%.
    pub(crate) zoom: Option<f64>,
}

/// What the export window says.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ExportTold {
    pub(crate) summary: String,
    /// Identity and name of what can be chosen, and whether it is.
    pub(crate) choices: Vec<(u64, &'static str, bool)>,
    pub(crate) ready: bool,
}

impl A11ySnapshot<'_> {
    /// The snapshot without its page, to compare renders cheaply. The caller
    /// pairs it with a value that changes whenever the page does.
    pub(crate) fn without_page(&self) -> A11ySnapshot<'static> {
        let A11ySnapshot {
            page: _,
            screen,
            dialog,
            can_close,
            accent,
            interface,
            recent,
            workspaces,
            projects,
            tool,
            selection,
            others,
            folded,
            filter,
            search,
            can_undo,
            can_redo,
            status,
            title,
            bounds,
            focus,
            dark,
            proportional,
            pieces,
            tabs,
            timeline_state,
            playing,
            time_ms,
            can_play,
            narrow,
            panel,
            prototype_state,
            can_import,
            import_summary,
            export,
            zoom,
        } = self.clone();
        A11ySnapshot {
            page: None,
            screen,
            dialog,
            can_close,
            accent,
            interface,
            recent,
            workspaces,
            projects,
            tool,
            selection,
            others,
            folded,
            filter,
            search,
            can_undo,
            can_redo,
            status,
            title,
            bounds,
            focus,
            dark,
            proportional,
            pieces,
            tabs,
            timeline_state,
            playing,
            time_ms,
            can_play,
            narrow,
            panel,
            prototype_state,
            can_import,
            import_summary,
            export,
            zoom,
        }
    }
}

pub(crate) fn build_accessibility_tree(snapshot: A11ySnapshot<'_>) -> TreeUpdate {
    let A11ySnapshot {
        screen,
        dialog,
        can_close,
        accent,
        interface,
        recent,
        workspaces,
        projects,
        tool,
        selection,
        others,
        folded,
        filter,
        search,
        page,
        can_undo,
        can_redo,
        status,
        title,
        bounds,
        focus,
        dark,
        proportional,
        pieces,
        tabs: panel_tabs,
        timeline_state,
        playing,
        time_ms,
        can_play,
        narrow,
        panel,
        prototype_state,
        can_import,
        import_summary,
        export,
        zoom,
    } = snapshot;
    let mut nodes = Vec::new();
    let mut root_children = vec![A11yNodeId(A11Y_NAV_GROUP), A11yNodeId(A11Y_CONTENT_GROUP)];
    if dialog.is_none() && !projects.is_empty() {
        root_children.insert(0, A11yNodeId(A11Y_PROJECTS));
        let mut list = A11yNode::new(A11yRole::TabList);
        let mut children = Vec::new();
        for (project, name, shown) in projects {
            let (id, close) = (
                A11yNodeId(A11Y_PROJECT_BASE + project),
                A11yNodeId(A11Y_PROJECT_CLOSE_BASE + project),
            );
            let mut tab = A11yNode::new(A11yRole::Tab);
            let mut button = A11yNode::new(A11yRole::Button);
            button.set_label(strings::close_named(&name));
            button.add_action(A11yAction::Click);
            tab.set_label(name);
            tab.set_selected(shown);
            tab.add_action(A11yAction::Click);
            tab.add_action(A11yAction::Focus);
            children.extend([id, close]);
            nodes.extend([(id, tab), (close, button)]);
        }
        let mut add = A11yNode::new(A11yRole::Button);
        add.set_label(strings::new_project());
        add.add_action(A11yAction::Click);
        children.push(A11yNodeId(A11Y_PROJECT_ADD));
        nodes.push((A11yNodeId(A11Y_PROJECT_ADD), add));
        list.set_label(strings::open_projects());
        list.set_children(children);
        nodes.push((A11yNodeId(A11Y_PROJECTS), list));
    }

    let mut navigation = A11yNode::new(A11yRole::TabList);
    let mut navigation_children = Vec::new();
    for (index, item) in Screen::ALL.into_iter().enumerate() {
        let id = A11Y_NAV_BASE + index as u64;
        let mut node = A11yNode::new(A11yRole::Tab);
        node.set_label(item.label());
        // Unselected tabs report `false` so they still expose a selection pattern.
        node.set_selected(screen == item);
        node.add_action(A11yAction::Click);
        node.add_action(A11yAction::Focus);
        navigation_children.push(A11yNodeId(id));
        nodes.push((A11yNodeId(id), node));
    }
    navigation.set_label(strings::sections());
    navigation.set_children(navigation_children);
    nodes.push((A11yNodeId(A11Y_NAV_GROUP), navigation));

    let mut content = A11yNode::new(A11yRole::Group);
    content.set_label(dialog.map_or(screen.label(), Dialog::title));
    let mut content_children = Vec::new();
    if dialog.is_none() && screen.edits() {
        let toolbar_id = A11yNodeId(A11Y_TOOLBAR_GROUP);
        let mut toolbar = A11yNode::new(A11yRole::Toolbar);
        let mut toolbar_children = Vec::new();
        for (index, item) in Tool::ALL.into_iter().enumerate() {
            let id = A11Y_TOOL_BASE + index as u64;
            let mut node = A11yNode::new(A11yRole::Button);
            node.set_label(item.label());
            if tool == item {
                node.set_toggled(accesskit::Toggled::True);
            } else {
                node.set_toggled(accesskit::Toggled::False);
            }
            node.add_action(A11yAction::Click);
            node.add_action(A11yAction::Focus);
            toolbar_children.push(A11yNodeId(id));
            nodes.push((A11yNodeId(id), node));
        }

        for (id, label, enabled) in [
            (A11Y_UNDO, strings::undo(), can_undo),
            (A11Y_REDO, strings::redo(), can_redo),
            (
                A11Y_DELETE,
                strings::delete_selection(),
                selection.is_some(),
            ),
        ] {
            toolbar_children.push(A11yNodeId(id));
            nodes.push(accessible_button(id, label, enabled, None));
        }
        for (id, label) in [
            (A11Y_ZOOM_OUT, strings::zoom_out().to_owned()),
            (
                A11Y_ZOOM_RESET,
                format!("{}: {}", strings::zoom_reset(), strings::zoom_percent(zoom)),
            ),
            (A11Y_ZOOM_IN, strings::zoom_in().to_owned()),
            (A11Y_ZOOM_FIT, strings::zoom_fit().to_owned()),
        ] {
            toolbar_children.push(A11yNodeId(id));
            nodes.push(accessible_button(id, &label, true, None));
        }
        toolbar.set_label(strings::tools_actions());
        toolbar.set_children(toolbar_children);
        content_children.push(toolbar_id);
        nodes.push((toolbar_id, toolbar));

        let mut field = A11yNode::new(A11yRole::SearchInput);
        field.set_label(strings::search_layers());
        field.set_value(search);
        field.add_action(A11yAction::Focus);
        field.add_action(A11yAction::SetValue);
        content_children.push(A11yNodeId(A11Y_LAYER_SEARCH));
        nodes.push((A11yNodeId(A11Y_LAYER_SEARCH), field));
        for (index, kind) in crate::layers::Kind::ALL.into_iter().enumerate() {
            let id = A11Y_LAYER_KIND_BASE + index as u64;
            let label = strings::only_kind(kind);
            content_children.push(A11yNodeId(id));
            nodes.push(accessible_button(
                id,
                label,
                true,
                Some(filter.kind == Some(kind)),
            ));
        }
        let mut layer_children = Vec::new();
        if let Some(page) = page {
            for crate::layers::Row { depth, node: layer } in
                crate::layers::listed(&page.nodes, &folded, &filter)
            {
                let Some(id) = A11Y_LAYER_BASE
                    .checked_add(layer.id.0)
                    .filter(|id| *id < A11Y_STATE_BASE)
                else {
                    continue;
                };
                let mut node = A11yNode::new(A11yRole::ListItem);
                node.set_label(layer.name.clone());
                node.set_level(depth + 1);
                if let Some(mark) = layer.mark {
                    node.set_description(strings::mark_name(mark));
                }
                node.set_selected(selection == Some(layer.id) || others.contains(&layer.id));
                if !filter.is_on() && !layer.children.is_empty() {
                    let open = !folded.contains(&layer.id);
                    node.set_expanded(open);
                    node.add_action(if open {
                        A11yAction::Collapse
                    } else {
                        A11yAction::Expand
                    });
                }
                node.add_action(A11yAction::Click);
                node.add_action(A11yAction::Focus);
                layer_children.push(A11yNodeId(id));
                nodes.push((A11yNodeId(id), node));
            }
        }
        let mut layers = A11yNode::new(A11yRole::List);
        layers.set_label(strings::layers());
        layers.set_children(layer_children);
        content_children.push(A11yNodeId(A11Y_LAYER_LIST));
        nodes.push((A11yNodeId(A11Y_LAYER_LIST), layers));
    }
    if dialog.is_none() && !panel_tabs.is_empty() {
        let mut list = A11yNode::new(A11yRole::TabList);
        list.set_label(strings::panels());
        let mut children = Vec::new();
        for (kind, shown) in panel_tabs {
            let place = PanelKind::LISTED.iter().position(|known| *known == kind);
            let Some(place) = place else { continue };
            let id = A11yNodeId(A11Y_TAB_BASE + place as u64);
            let mut tab = A11yNode::new(A11yRole::Tab);
            tab.set_label(strings::panel_name(kind));
            tab.set_selected(shown);
            tab.add_action(A11yAction::Click);
            tab.add_action(A11yAction::Focus);
            children.push(id);
            nodes.push((id, tab));
        }
        list.set_children(children);
        nodes.push((A11yNodeId(A11Y_TABS), list));
        content_children.push(A11yNodeId(A11Y_TABS));
    }
    let mut controls = Vec::new();
    if dialog.is_none() {
        for (kind, open) in pieces {
            let place = PanelKind::LISTED.iter().position(|known| *known == kind);
            controls.extend(place.map(|place| {
                let id = A11Y_PIECE_BASE + place as u64;
                (id, strings::panel_name(kind), true, Some(open))
            }));
        }
    }
    match (dialog, screen) {
        (Some(Dialog::Documents), _) => {
            for (index, mode) in Screen::ALL.into_iter().enumerate() {
                controls.push((A11Y_TASK_BASE + index as u64, mode.task(), true, None));
            }
            controls.extend([
                (A11Y_NEW, strings::new_document(), true, None),
                (A11Y_OPEN, strings::open_document(), true, None),
                (A11Y_IMPORT, strings::open_import(), true, None),
                (A11Y_SAMPLE, strings::open_sample(), true, None),
            ]);
            controls.push((A11Y_WORKSPACE_NEW, strings::new_workspace(), true, None));
            let numbered = |base: u64, names: Vec<String>| {
                let place = move |(index, name)| (base + index as u64, name);
                names.into_iter().enumerate().map(place)
            };
            let buttons =
                numbered(A11Y_WORKSPACE_BASE, workspaces).chain(numbered(A11Y_RECENT_BASE, recent));
            for (id, name) in buttons {
                let id = A11yNodeId(id);
                let mut node = A11yNode::new(A11yRole::Button);
                node.set_label(name);
                node.add_action(A11yAction::Click);
                node.add_action(A11yAction::Focus);
                nodes.push((id, node));
                content_children.push(id);
            }
        }
        (None, Screen::Design | Screen::Animate) => {
            let timeline = screen == Screen::Animate;
            if let Some(page) =
                page.filter(|page| !filter.is_on() && crate::layers::nested(&page.nodes))
            {
                let label = if crate::layers::any_open(&page.nodes, &folded) {
                    strings::fold_all()
                } else {
                    strings::unfold_all()
                };
                controls.push((A11Y_FOLD_ALL, label, true, None));
            }
            controls.push((A11Y_TIMELINE, strings::timeline(), true, Some(timeline)));
            if timeline {
                controls.push((
                    A11Y_PLAY,
                    if playing {
                        strings::pause()
                    } else {
                        strings::play()
                    },
                    can_play,
                    Some(playing),
                ));
                let (channel, sequence, easing) = timeline_state.unwrap_or((
                    crate::timeline::Channel::Property(designer_core::Property::X),
                    None,
                    designer_core::Easing::Linear,
                ));
                let selected = page.and_then(|p| selection.and_then(|id| p.node(id)));
                let editable = selected.is_some_and(|n| !n.locked);
                for (i, property) in designer_core::Property::ALL.into_iter().enumerate() {
                    controls.push((
                        6000 + i as u64,
                        strings::property_label(property),
                        true,
                        Some(channel == crate::timeline::Channel::Property(property)),
                    ));
                }
                if selected.is_some_and(|n| matches!(n.kind, designer_core::NodeKind::Path { .. }))
                {
                    controls.push((
                        6005,
                        strings::shape_channel(),
                        true,
                        Some(channel == crate::timeline::Channel::Shape),
                    ));
                }
                let has_key = page.zip(selection).is_some_and(|(p, id)| {
                    let seq = sequence.and_then(|s| p.animation.sequence(s));
                    let (offset, duration) = sequence
                        .and_then(|s| p.animation.sequence_timing(s))
                        .map_or((0, p.animation.duration_ms), |(o, d, _)| (o, d));
                    let local = time_ms.saturating_sub(offset).min(duration);
                    if channel == crate::timeline::Channel::Shape {
                        seq.map_or(&p.animation.morph_tracks, |s| &s.morph_tracks)
                            .iter()
                            .find(|t| t.node == id)
                            .is_some_and(|t| t.keys.iter().any(|k| k.time_ms == local))
                    } else {
                        seq.map_or(&p.animation.tracks, |s| &s.tracks)
                            .iter()
                            .find(|t| t.node == id && t.property == channel.property())
                            .is_some_and(|t| t.keys.iter().any(|k| k.time_ms == local))
                    }
                });
                controls.extend([
                    (
                        6010,
                        if channel == crate::timeline::Channel::Shape {
                            strings::set_shape()
                        } else {
                            strings::add_key()
                        },
                        editable,
                        None,
                    ),
                    (6011, strings::remove_key(), editable && has_key, None),
                    (6012, strings::easing_label(easing), editable, None),
                ]);
                if let Some(values) = crate::easing_editor::values(easing) {
                    for (i, value) in values.into_iter().enumerate() {
                        let id = A11yNodeId(6020 + i as u64);
                        let mut field = A11yNode::new(A11yRole::TextInput);
                        field.set_label(strings::EASING_FIELDS[i]);
                        field.set_value(value.to_string());
                        if editable {
                            field.add_action(A11yAction::Focus);
                            field.add_action(A11yAction::SetValue);
                        } else {
                            field.set_disabled();
                        }
                        nodes.push((id, field));
                        content_children.push(id);
                    }
                }
                let mut time = A11yNode::new(A11yRole::Label);
                time.set_value(if playing {
                    strings::playing().to_owned()
                } else {
                    strings::milliseconds(time_ms)
                });
                nodes.push((A11yNodeId(A11Y_TIME), time));
                content_children.push(A11yNodeId(A11Y_TIME));
            }
            let selected = selection.and_then(|id| page.and_then(|p| p.node(id)));
            let mut canvas = A11yNode::new(A11yRole::Group);
            canvas.set_label(format!(
                "{}: {}",
                NarrowPanel::Canvas.label(),
                selected.map_or_else(
                    || strings::nothing_selected().to_owned(),
                    |n| n.name.clone()
                )
            ));
            nodes.push((A11yNodeId(A11Y_CANVAS), canvas));
            content_children.push(A11yNodeId(A11Y_CANVAS));
            if let Some(n) = selected {
                // Editable properties are exposed as fields further below;
                // only the read-only ones are labels.
                for (index, (label, value)) in
                    [(strings::kind(), strings::kind_label(&n.kind).to_owned())]
                        .into_iter()
                        .enumerate()
                {
                    let id = A11yNodeId(A11Y_PROPERTY_BASE + index as u64);
                    let mut node = A11yNode::new(A11yRole::Label);
                    node.set_label(label);
                    node.set_value(format!("{label}: {value}"));
                    nodes.push((id, node));
                    content_children.push(id);
                }
            }
            if let Some(n) = selected {
                let extra = match &n.kind {
                    designer_core::NodeKind::Text { content, .. } => {
                        Some((strings::content(), content.clone()))
                    }
                    _ => None,
                };
                if let Some((label, value)) = extra {
                    let mut node = A11yNode::new(A11yRole::Label);
                    node.set_label(label);
                    node.set_value(format!("{label}: {value}"));
                    nodes.push((A11yNodeId(A11Y_PROPERTY_EXTRA), node));
                    content_children.push(A11yNodeId(A11Y_PROPERTY_EXTRA));
                }
            }
            if narrow {
                let mut tabs = A11yNode::new(A11yRole::TabList);
                tabs.set_label(strings::sections());
                let mut children = Vec::new();
                for (index, item) in NarrowPanel::ALL.into_iter().enumerate() {
                    let id = A11yNodeId(A11Y_PANEL_BASE + index as u64);
                    let mut node = A11yNode::new(A11yRole::Tab);
                    node.set_label(item.label());
                    node.set_selected(item == panel);
                    node.add_action(A11yAction::Click);
                    node.add_action(A11yAction::Focus);
                    nodes.push((id, node));
                    children.push(id);
                }
                tabs.set_children(children);
                nodes.push((A11yNodeId(A11Y_PANELS), tabs));
                content_children.push(A11yNodeId(A11Y_PANELS));
            }
        }
        (None, Screen::Preview) => {
            let can_create = selection.is_some()
                && page.is_some_and(|p| {
                    p.prototype.states.len() < designer_core::MAX_PROTOTYPE_STATES
                });
            controls.extend([
                (A11Y_HOVER, strings::create_hover_state(), can_create, None),
                (A11Y_CLICK, strings::create_click_state(), can_create, None),
                (
                    A11Y_REMOVE_STATE,
                    strings::remove_prototype_state(),
                    prototype_state != designer_core::INITIAL_STATE,
                    None,
                ),
            ]);
            let mut list = A11yNode::new(A11yRole::List);
            list.set_label(strings::prototype_states());
            let mut children = Vec::new();
            if let Some(page) = page {
                for state in &page.prototype.states {
                    // Reserve the upper half for prototype identities.
                    if let Some(raw) = A11Y_STATE_BASE.checked_add(state.id.0) {
                        let id = A11yNodeId(raw);
                        let mut node = A11yNode::new(A11yRole::ListItem);
                        node.set_label(state.name.clone());
                        node.set_selected(state.id == prototype_state);
                        node.add_action(A11yAction::Click);
                        node.add_action(A11yAction::Focus);
                        nodes.push((id, node));
                        children.push(id);
                    }
                }
            }
            list.set_children(children);
            nodes.push((A11yNodeId(A11Y_STATES), list));
            content_children.push(A11yNodeId(A11Y_STATES));
        }
        (Some(Dialog::Import), _) => {
            controls.extend([
                (A11Y_IMPORT_PICK, strings::import_pick_file(), true, None),
                (A11Y_IMPORT_APPLY, strings::import_apply(), can_import, None),
            ]);
            let mut node = A11yNode::new(A11yRole::Label);
            node.set_value(import_summary);
            nodes.push((A11yNodeId(A11Y_IMPORT_SUMMARY), node));
            content_children.push(A11yNodeId(A11Y_IMPORT_SUMMARY));
        }
        (Some(Dialog::Export), _) => {
            if let Some(export) = export {
                for (id, label, chosen) in &export.choices {
                    controls.push((*id, *label, true, Some(*chosen)));
                }
                controls.push((A11Y_EXPORT_GO, strings::export(), export.ready, None));
                let mut node = A11yNode::new(A11yRole::Label);
                node.set_value(export.summary);
                nodes.push((A11yNodeId(A11Y_EXPORT_SUMMARY), node));
                content_children.push(A11yNodeId(A11Y_EXPORT_SUMMARY));
            }
        }
        (Some(Dialog::Settings), _) => {
            controls.push((A11Y_THEME, strings::theme_dark(), true, Some(dark)));
            for (index, language) in Language::ALL.into_iter().enumerate() {
                controls.push((
                    A11Y_LANGUAGE_BASE + index as u64,
                    strings::language_label(language),
                    true,
                    Some(language == designer_engine::language::current()),
                ));
            }
            for (index, item) in Accent::ALL.into_iter().enumerate() {
                controls.push((
                    A11Y_ACCENT_BASE + index as u64,
                    strings::accent_label(item),
                    true,
                    Some(item == accent),
                ));
            }
            for (index, item) in Interface::ALL.into_iter().enumerate() {
                controls.push((
                    A11Y_INTERFACE_BASE + index as u64,
                    strings::interface(item).0,
                    true,
                    Some(item == interface),
                ));
            }
        }
    }
    if dialog.is_some() {
        controls.push((A11Y_CLOSE, strings::close_window(), can_close, None));
    } else {
        controls.extend([
            (A11Y_DOCUMENTS, strings::open_documents(), true, None),
            (A11Y_SAVE, strings::save(), true, None),
            (A11Y_SAVE_AS, strings::save_as(), true, None),
            (A11Y_EXPORT, strings::export(), true, None),
            (A11Y_SETTINGS, Dialog::Settings.title(), true, None),
        ]);
    }
    for (raw, label, enabled, toggled) in controls {
        nodes.push(accessible_button(raw, label, enabled, toggled));
        content_children.push(A11yNodeId(raw));
    }
    if let Some(status) = status {
        let mut status_node = A11yNode::new(A11yRole::Status);
        status_node.set_label(status.as_str());
        status_node.set_live(accesskit::Live::Polite);
        content_children.push(A11yNodeId(A11Y_STATUS_NODE));
        nodes.push((A11yNodeId(A11Y_STATUS_NODE), status_node));
    }
    if dialog.is_none()
        && let Some(page) = page
    {
        let mut rows = Vec::new();
        flatten(&page.nodes, 0, &mut rows);
        if screen.edits() {
            for (_, n) in rows {
                // Raise and lower exist only for the selected layer; finding
                // a layer's siblings walks the tree, so only do it there.
                let selected = selection == Some(n.id);
                for (index, label, enabled, toggled) in [
                    (0, strings::visible(), !n.locked, Some(n.visible)),
                    (1, strings::locked(), true, Some(n.locked)),
                    (
                        2,
                        strings::raise_layer(),
                        selected
                            && !n.locked
                            && crate::inspector::reorder(&page.nodes, n.id, true).is_some(),
                        None,
                    ),
                    (
                        3,
                        strings::lower_layer(),
                        selected
                            && !n.locked
                            && crate::inspector::reorder(&page.nodes, n.id, false).is_some(),
                        None,
                    ),
                ] {
                    // Raise and lower exist only for the selected layer.
                    if index >= 2 && !selected {
                        continue;
                    }
                    let id = A11Y_LAYER_CONTROL_BASE + n.id.0 * 4 + index;
                    let mut control = A11yNode::new(A11yRole::Button);
                    control.set_label(format!("{label}: {}", n.name));
                    if let Some(v) = toggled {
                        control.set_toggled(if v {
                            accesskit::Toggled::True
                        } else {
                            accesskit::Toggled::False
                        });
                    }
                    if enabled {
                        control.add_action(A11yAction::Click);
                        control.add_action(A11yAction::Focus);
                    } else {
                        control.set_disabled();
                    }
                    nodes.push((A11yNodeId(id), control));
                    content_children.push(A11yNodeId(id));
                }
            }
        }
        if let Some(n) = selection.and_then(|id| page.node(id)) {
            let mut effective = n.clone();
            let overrides = if screen == Screen::Preview {
                page.prototype
                    .state(prototype_state)
                    .and_then(|s| s.overrides.iter().find(|o| o.node == n.id))
            } else {
                None
            };
            if let Some(o) = overrides {
                if let Some(b) = o.bounds {
                    effective.bounds = b;
                }
                if let Some(f) = o.fill {
                    effective.fill = match f {
                        designer_core::FillOverride::Clear => None,
                        designer_core::FillOverride::Set(c) => Some(c),
                    };
                }
                if let Some(v) = o.opacity {
                    effective.opacity = v;
                }
            }
            for field in crate::inspector::Field::ALL
                .into_iter()
                .filter(|f| f.available(n))
            {
                use crate::inspector::Field;
                let toggle = field.is_toggle();
                let enabled = field.editable_on(n);
                let mut control = A11yNode::new(if toggle {
                    A11yRole::CheckBox
                } else {
                    A11yRole::TextInput
                });
                control.set_label(field.label());
                control.set_value(field.value(&effective));
                if toggle {
                    control.set_toggled(if field.value(n) == "true" {
                        accesskit::Toggled::True
                    } else {
                        accesskit::Toggled::False
                    });
                }
                if enabled {
                    control.add_action(A11yAction::Focus);
                    control.add_action(if toggle {
                        A11yAction::Click
                    } else {
                        A11yAction::SetValue
                    });
                } else {
                    control.set_disabled();
                }
                let id = A11yNodeId(A11Y_EDIT_BASE + field as u64);
                nodes.push((id, control));
                content_children.push(id);
                if screen == Screen::Preview
                    && matches!(
                        field,
                        Field::X
                            | Field::Y
                            | Field::Width
                            | Field::Height
                            | Field::Fill
                            | Field::Opacity
                            | Field::Rotation
                    )
                {
                    let id = A11Y_RESET_BASE + field as u64;
                    nodes.push(accessible_button(
                        id,
                        strings::reset_override(),
                        enabled,
                        None,
                    ));
                    content_children.push(A11yNodeId(id));
                }
            }
            use crate::inspector::{Choice, Field};
            if Field::Fill.available(n) {
                nodes.push(accessible_button(
                    A11Y_NO_FILL,
                    strings::no_fill(),
                    !n.locked,
                    Some(effective.fill.is_none()),
                ));
                content_children.push(A11yNodeId(A11Y_NO_FILL));
            }
            if Field::Width.available(n) {
                nodes.push(accessible_button(
                    A11Y_PROPORTIONAL,
                    strings::keep_proportions(),
                    true,
                    Some(proportional),
                ));
                content_children.push(A11yNodeId(A11Y_PROPORTIONAL));
            }
            let parent = crate::inspector::parent_of(page, n.id);
            for (index, choice) in Choice::all().into_iter().enumerate() {
                if choice.available_in(n, parent) {
                    let id = A11Y_CHOICE_BASE + index as u64;
                    nodes.push(accessible_button(
                        id,
                        &strings::choice_accessible_label(choice),
                        !n.locked,
                        Some(choice.active(n)),
                    ));
                    content_children.push(A11yNodeId(id));
                }
            }
            if matches!(n.kind, designer_core::NodeKind::Frame { .. })
                && !crate::inspector::is_copy(n)
            {
                nodes.push(accessible_button(
                    A11Y_AUTO_LAYOUT,
                    strings::auto_layout(),
                    !n.locked,
                    Some(n.layout.auto.is_some()),
                ));
                content_children.push(A11yNodeId(A11Y_AUTO_LAYOUT));
            }
            if matches!(n.kind, designer_core::NodeKind::Image { .. }) {
                nodes.push(accessible_button(
                    A11Y_ORIGINAL_SIZE,
                    strings::original_size(),
                    !n.locked,
                    None,
                ));
                content_children.push(A11yNodeId(A11Y_ORIGINAL_SIZE));
            }
            if Field::StrokeColor.available(n) {
                nodes.push(accessible_button(
                    A11Y_STROKE,
                    if n.stroke.is_some() {
                        strings::remove_stroke()
                    } else {
                        strings::add_stroke()
                    },
                    !n.locked,
                    None,
                ));
                content_children.push(A11yNodeId(A11Y_STROKE));
            }
        }
    }
    content.set_children(content_children);
    nodes.push((A11yNodeId(A11Y_CONTENT_GROUP), content));

    let mut root = A11yNode::new(A11yRole::Window);
    root.set_label(title);
    root.set_children(root_children);
    root.set_bounds(bounds);
    nodes.push((A11yNodeId(0), root));
    let focus = if nodes.iter().any(|(id, _)| *id == focus) {
        focus
    } else {
        A11yNodeId(0)
    };
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(A11yNodeId(0))),
        tree_id: TreeId::ROOT,
        focus,
    }
}

fn accessible_button(
    id: u64,
    label: &str,
    enabled: bool,
    toggled: Option<bool>,
) -> (A11yNodeId, A11yNode) {
    let mut node = A11yNode::new(A11yRole::Button);
    node.set_label(label);
    if enabled {
        node.add_action(A11yAction::Click);
        node.add_action(A11yAction::Focus);
    } else {
        node.set_disabled();
    }
    if let Some(v) = toggled {
        node.set_toggled(if v {
            accesskit::Toggled::True
        } else {
            accesskit::Toggled::False
        });
    }
    (A11yNodeId(id), node)
}

fn flatten<'a>(nodes: &'a [SharedNode], depth: usize, rows: &mut Vec<(usize, &'a Node)>) {
    // Topmost layer first, as painted last.
    for node in nodes.iter().rev() {
        rows.push((depth, node));
        flatten(&node.children, depth + 1, rows);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn editable_properties_expose_values_and_set_value_actions() {
        let mut doc = designer_core::sample_document();
        let id = doc.pages[0].nodes[0].id;
        for locked in [false, true] {
            doc.pages[0].nodes[0].locked = locked;
            let mut state = snapshot(Screen::Design);
            state.page = Some(&doc.pages[0]);
            state.selection = Some(id);
            let tree = build_accessibility_tree(state);
            for field in crate::inspector::Field::ALL
                .into_iter()
                .filter(|f| f.available(&doc.pages[0].nodes[0]))
            {
                let node = &tree
                    .nodes
                    .iter()
                    .find(|(id, _)| id.0 == A11Y_EDIT_BASE + field as u64)
                    .unwrap()
                    .1;
                assert_eq!(node.label(), Some(field.label()));
                assert_eq!(
                    node.is_disabled(),
                    locked && field != crate::inspector::Field::Locked
                );
                if !matches!(
                    field,
                    crate::inspector::Field::Visible
                        | crate::inspector::Field::Locked
                        | crate::inspector::Field::Clips
                ) {
                    assert_eq!(node.role(), A11yRole::TextInput);
                    assert_eq!(node.supports_action(A11yAction::SetValue), !locked);
                }
            }
        }
    }
    use super::*;

    #[test]
    fn selectable_groups_always_expose_selection_state() {
        let mut doc = designer_core::sample_document();
        doc.pages[0]
            .prototype
            .states
            .push(designer_core::PrototypeState {
                id: designer_core::PrototypeStateId(999),
                name: "Other".into(),
                overrides: vec![],
            });
        let page = &doc.pages[0];
        for screen in Screen::ALL {
            let mut state = snapshot(screen);
            state.page = Some(page);
            state.selection = Some(page.nodes[0].id);
            state.prototype_state = designer_core::PrototypeStateId(999);
            let tree = build_accessibility_tree(state);
            let mut groups = vec![(A11Y_NAV_GROUP, A11yRole::Tab), (A11Y_TABS, A11yRole::Tab)];
            if screen.edits() {
                groups.extend([
                    (A11Y_LAYER_LIST, A11yRole::ListItem),
                    (A11Y_PANELS, A11yRole::Tab),
                ]);
            } else if screen == Screen::Preview {
                groups.push((A11Y_STATES, A11yRole::ListItem));
            }
            for (group, role) in groups {
                let parent = &tree
                    .nodes
                    .iter()
                    .find(|(id, _)| id.0 == group)
                    .expect("group")
                    .1;
                let mut selected = 0;
                for child in parent.children() {
                    let node = &tree
                        .nodes
                        .iter()
                        .find(|(id, _)| id == child)
                        .expect("child")
                        .1;
                    assert_eq!(node.role(), role);
                    match node.is_selected() {
                        Some(true) => selected += 1,
                        Some(false) => {}
                        None => panic!("selection pattern missing for {child:?}"),
                    }
                }
                assert_eq!(selected, 1, "group {group}");
            }
        }
    }

    #[test]
    fn playback_time_does_not_change_tree() {
        let mut a = snapshot(Screen::Design);
        a.playing = true;
        let mut b = a.clone();
        b.time_ms += 123;
        assert_eq!(build_accessibility_tree(a), build_accessibility_tree(b));
    }

    #[test]
    fn controls_states_and_ranges_are_consistent() {
        let expected = [
            (
                window(Dialog::Documents),
                vec![
                    A11Y_NEW,
                    A11Y_OPEN,
                    A11Y_IMPORT,
                    A11Y_SAMPLE,
                    A11Y_TASK_BASE,
                    A11Y_RECENT_BASE,
                    A11Y_CLOSE,
                ],
            ),
            (
                snapshot(Screen::Animate),
                vec![
                    A11Y_DOCUMENTS,
                    A11Y_SAVE,
                    A11Y_SAVE_AS,
                    A11Y_SETTINGS,
                    A11Y_UNDO,
                    A11Y_REDO,
                    A11Y_DELETE,
                    A11Y_ZOOM_OUT,
                    A11Y_ZOOM_RESET,
                    A11Y_ZOOM_IN,
                    A11Y_ZOOM_FIT,
                    A11Y_PIECE_BASE + 6,
                    A11Y_TIMELINE,
                    A11Y_PLAY,
                ],
            ),
            (
                snapshot(Screen::Preview),
                vec![A11Y_HOVER, A11Y_CLICK, A11Y_REMOVE_STATE],
            ),
            (
                window(Dialog::Import),
                vec![A11Y_IMPORT_PICK, A11Y_IMPORT_APPLY],
            ),
            (
                window(Dialog::Settings),
                vec![
                    A11Y_THEME,
                    A11Y_LANGUAGE_BASE,
                    A11Y_ACCENT_BASE,
                    A11Y_INTERFACE_BASE,
                    A11Y_CLOSE,
                ],
            ),
        ];
        for (state, ids) in expected {
            let tree = build_accessibility_tree(state);
            for id in ids {
                let node = &tree
                    .nodes
                    .iter()
                    .find(|(n, _)| n.0 == id)
                    .expect("control")
                    .1;
                assert_eq!(node.role(), A11yRole::Button);
                if !node.is_disabled() {
                    assert!(node.supports_action(A11yAction::Click));
                }
            }
        }
        for (state, id) in [
            (snapshot(Screen::Design), A11Y_TOOL_BASE),
            (snapshot(Screen::Animate), A11Y_TIMELINE),
            (snapshot(Screen::Design), A11Y_PIECE_BASE),
            (window(Dialog::Settings), A11Y_THEME),
        ] {
            let tree = build_accessibility_tree(state);
            assert_eq!(
                tree.nodes
                    .iter()
                    .find(|(n, _)| n.0 == id)
                    .unwrap()
                    .1
                    .toggled(),
                Some(accesskit::Toggled::True)
            );
        }
        let mut state = snapshot(Screen::Design);
        state.narrow = false;
        assert!(
            !build_accessibility_tree(state)
                .nodes
                .iter()
                .any(|(id, _)| id.0 == A11Y_PANELS)
        );
        let doc = designer_core::sample_document();
        let mut state = snapshot(Screen::Design);
        state.page = Some(&doc.pages[0]);
        for (folded, label) in [
            (Default::default(), strings::fold_all()),
            (
                crate::layers::parents(&doc.pages[0].nodes)
                    .into_iter()
                    .collect(),
                strings::unfold_all(),
            ),
        ] {
            let mut state = state.clone();
            state.folded = folded;
            let tree = build_accessibility_tree(state);
            let button = tree.nodes.iter().find(|(id, _)| id.0 == A11Y_FOLD_ALL);
            assert_eq!(button.expect("a button").1.label(), Some(label));
        }
        let mut looking = state.clone();
        looking.search = "nothing is called this".into();
        looking.filter.search(&looking.search);
        let tree = build_accessibility_tree(looking);
        let told = |id| tree.nodes.iter().find(|(own, _)| own.0 == id);
        let field = &told(A11Y_LAYER_SEARCH).expect("a field").1;
        assert_eq!(field.value(), Some("nothing is called this"));
        assert!(field.supports_action(A11yAction::SetValue));
        assert!(
            told(A11Y_LAYER_LIST)
                .expect("a list")
                .1
                .children()
                .is_empty()
        );
        assert!(told(A11Y_FOLD_ALL).is_none(), "nothing to fold");
        state.selection = Some(doc.pages[0].nodes[0].id);
        let tree = build_accessibility_tree(state);
        let width = &tree
            .nodes
            .iter()
            .find(|(id, _)| id.0 == A11Y_EDIT_BASE + crate::inspector::Field::Width as u64)
            .unwrap()
            .1;
        assert_eq!(width.label(), Some(strings::width()));
        assert_eq!(
            width.value(),
            Some(crate::inspector::number(doc.pages[0].nodes[0].bounds.width).as_str())
        );
        // The kind is the only read-only property label left.
        assert!(
            tree.nodes
                .iter()
                .find(|(id, _)| id.0 == A11Y_PROPERTY_BASE)
                .unwrap()
                .1
                .value()
                .unwrap()
                .starts_with(strings::kind())
        );
        assert!(
            !tree
                .nodes
                .iter()
                .any(|(id, _)| id.0 == A11Y_PROPERTY_BASE + 1)
        );
        let mut state = snapshot(Screen::Preview);
        state.page = Some(&doc.pages[0]);
        let tree = build_accessibility_tree(state);
        assert_eq!(
            tree.nodes
                .iter()
                .find(|(id, _)| id.0 == A11Y_STATE_BASE)
                .unwrap()
                .1
                .is_selected(),
            Some(true)
        );
    }

    #[test]
    fn labels_and_disabled_controls_expose_correct_properties() {
        for (state, ids) in [
            (
                snapshot(Screen::Animate),
                vec![A11Y_UNDO, A11Y_REDO, A11Y_DELETE, A11Y_PLAY],
            ),
            (
                snapshot(Screen::Preview),
                vec![A11Y_HOVER, A11Y_CLICK, A11Y_REMOVE_STATE],
            ),
            (window(Dialog::Import), vec![A11Y_IMPORT_APPLY]),
        ] {
            let tree = build_accessibility_tree(state);
            for id in ids {
                let node = &tree
                    .nodes
                    .iter()
                    .find(|(n, _)| n.0 == id)
                    .expect("disabled control")
                    .1;
                assert!(node.is_disabled());
                assert!(!node.supports_action(A11yAction::Click));
                assert!(!node.supports_action(A11yAction::Focus));
            }
        }
        for screen in Screen::ALL {
            let tree = build_accessibility_tree(snapshot(screen));
            for (_, node) in tree.nodes {
                if node.role() == A11yRole::Label {
                    assert!(node.value().is_some_and(|value| !value.is_empty()));
                }
                if node.is_disabled() {
                    assert!(!node.supports_action(A11yAction::Click));
                    assert!(!node.supports_action(A11yAction::Focus));
                }
            }
        }
    }

    #[test]
    fn fixed_ids_and_ranges_are_disjoint() {
        let fixed = [
            A11Y_NAV_GROUP,
            A11Y_CONTENT_GROUP,
            A11Y_STATUS_NODE,
            A11Y_LAYER_LIST,
            A11Y_TOOLBAR_GROUP,
            A11Y_TIME,
            A11Y_CANVAS,
            A11Y_PANELS,
            A11Y_STATES,
            A11Y_IMPORT_SUMMARY,
            A11Y_UNDO,
            A11Y_REDO,
            A11Y_DELETE,
            A11Y_NEW,
            A11Y_OPEN,
            A11Y_SAVE_AS,
            A11Y_SAMPLE,
            A11Y_LANGUAGE_BASE,
            A11Y_LANGUAGE_BASE + 1,
            A11Y_FOLD_ALL,
            A11Y_LAYER_SEARCH,
            A11Y_LAYER_KIND_BASE,
            A11Y_LAYER_KIND_LAST,
            A11Y_TIMELINE,
            A11Y_PLAY,
            A11Y_HOVER,
            A11Y_CLICK,
            A11Y_REMOVE_STATE,
            A11Y_IMPORT_PICK,
            A11Y_IMPORT_APPLY,
            A11Y_THEME,
            A11Y_PROPERTY_EXTRA,
            A11Y_SAVE,
            A11Y_DOCUMENTS,
            A11Y_SETTINGS,
            A11Y_CLOSE,
            A11Y_IMPORT,
        ];
        let mut ids = std::collections::HashSet::new();
        for id in fixed {
            assert!(ids.insert(id));
        }
        for range in [
            A11Y_NAV_BASE..A11Y_NAV_BASE + Screen::ALL.len() as u64,
            A11Y_PIECE_BASE..A11Y_PIECE_BASE + PanelKind::LISTED.len() as u64,
            A11Y_TABS..A11Y_TAB_BASE + PanelKind::LISTED.len() as u64,
            A11Y_TOOL_BASE..A11Y_TOOL_BASE + Tool::ALL.len() as u64,
            A11Y_PANEL_BASE..A11Y_PANEL_LAST + 1,
            A11Y_PROPERTY_BASE..A11Y_PROPERTY_BASE + 11,
            A11Y_ACCENT_BASE..A11Y_ACCENT_BASE + Accent::ALL.len() as u64,
            A11Y_INTERFACE_BASE..A11Y_INTERFACE_BASE + Interface::ALL.len() as u64,
            A11Y_FILM_BASE..A11Y_FILM_LAST + 1,
            A11Y_EXPORT_BASE..A11Y_EXPORT_LAST + 1,
            A11Y_TASK_BASE..A11Y_TASK_BASE + Screen::ALL.len() as u64,
            A11Y_RECENT_BASE..A11Y_RECENT_BASE + designer_engine::preferences::MAX_RECENT as u64,
        ] {
            for id in range {
                assert!(ids.insert(id));
            }
        }
        assert!(ids.iter().all(|id| *id < A11Y_LAYER_BASE));
        const { assert!(A11Y_LAYER_BASE < A11Y_STATE_BASE) };
    }

    fn snapshot(screen: Screen) -> A11ySnapshot<'static> {
        A11ySnapshot {
            screen,
            dialog: None,
            can_close: true,
            accent: Accent::Plum,
            interface: Interface::Clear,
            recent: vec!["Tienda".into()],
            workspaces: Vec::new(),
            projects: vec![(1, "Percha".into(), true), (4, "Tienda".into(), false)],
            tool: Tool::Move,
            selection: None,
            others: Vec::new(),
            folded: Default::default(),
            filter: Default::default(),
            search: String::new(),
            page: None,
            can_undo: false,
            can_redo: false,
            status: Some("ready".into()),
            title: "test".into(),
            bounds: A11yRect::new(0.0, 0.0, 800.0, 600.0),
            focus: A11yNodeId(u64::MAX),
            dark: true,
            proportional: false,
            pieces: PanelKind::LISTED.map(|kind| (kind, true)).to_vec(),
            tabs: vec![(PanelKind::Pages, false), (PanelKind::Layers, true)],
            timeline_state: None,
            playing: false,
            time_ms: 100,
            can_play: false,
            narrow: true,
            panel: NarrowPanel::Canvas,
            prototype_state: designer_core::INITIAL_STATE,
            can_import: false,
            import_summary: "none".into(),
            export: None,
            zoom: Some(1.0),
        }
    }
    fn window(dialog: Dialog) -> A11ySnapshot<'static> {
        A11ySnapshot {
            dialog: Some(dialog),
            ..snapshot(Screen::Design)
        }
    }

    #[test]
    fn open_projects_are_tabs_that_can_be_shown_and_closed() {
        let tree = build_accessibility_tree(snapshot(Screen::Design));
        let find = |id: u64| tree.nodes.iter().find(|(n, _)| n.0 == id).map(|n| &n.1);
        let second = find(A11Y_PROJECT_BASE + 4).expect("a tab");
        assert_eq!(second.label(), Some("Tienda"));
        assert_eq!(second.is_selected(), Some(false));
        assert!(second.supports_action(A11yAction::Click));
        assert!(find(A11Y_PROJECT_CLOSE_BASE + 4).is_some());
        // Behind a window they are out of reach.
        let tree = build_accessibility_tree(window(Dialog::Settings));
        assert!(tree.nodes.iter().all(|(id, _)| id.0 != A11Y_PROJECTS));
    }

    #[test]
    fn a_window_hides_the_workspace_and_offers_its_own_controls() {
        let doc = designer_core::sample_document();
        for dialog in Dialog::ALL {
            let mut state = window(dialog);
            state.page = Some(&doc.pages[0]);
            state.selection = Some(doc.pages[0].nodes[0].id);
            let tree = build_accessibility_tree(state.clone());
            let find = |id: u64| tree.nodes.iter().find(|(n, _)| n.0 == id).map(|n| &n.1);
            assert!(find(A11Y_CANVAS).is_none() && find(A11Y_LAYER_LIST).is_none());
            assert_eq!(
                find(A11Y_CONTENT_GROUP).expect("content").label(),
                Some(dialog.title())
            );
            assert!(!find(A11Y_CLOSE).expect("close").is_disabled());
            state.can_close = false;
            let tree = build_accessibility_tree(state);
            let close = tree.nodes.iter().find(|(n, _)| n.0 == A11Y_CLOSE);
            assert!(close.expect("close").1.is_disabled());
        }
        let tree = build_accessibility_tree(window(Dialog::Documents));
        let recent = tree.nodes.iter().find(|(n, _)| n.0 == A11Y_RECENT_BASE);
        assert_eq!(recent.expect("recent").1.label(), Some("Tienda"));
        let tree = build_accessibility_tree(window(Dialog::Settings));
        let chosen = |base: u64, len: usize| -> Vec<u64> {
            let nodes = tree.nodes.iter().filter(|(id, node)| {
                (base..base + len as u64).contains(&id.0)
                    && node.toggled() == Some(accesskit::Toggled::True)
            });
            nodes.map(|(id, _)| id.0 - base).collect()
        };
        assert_eq!(chosen(A11Y_ACCENT_BASE, Accent::ALL.len()).len(), 1);
        assert_eq!(chosen(A11Y_INTERFACE_BASE, Interface::ALL.len()), [1]);
    }

    #[test]
    fn all_screens_have_unique_closed_trees_and_selected_navigation() {
        for (index, screen) in Screen::ALL.into_iter().enumerate() {
            let state = snapshot(screen);
            assert_eq!(state, state.clone());
            let tree = build_accessibility_tree(state.clone());
            assert_eq!(tree, build_accessibility_tree(state));
            let ids: std::collections::HashSet<_> = tree.nodes.iter().map(|(id, _)| *id).collect();
            assert_eq!(ids.len(), tree.nodes.len());
            for (_, node) in &tree.nodes {
                for child in node.children() {
                    assert!(ids.contains(child));
                }
                if node.is_disabled() {
                    assert!(!node.supports_action(A11yAction::Click));
                }
            }
            let root = &tree.nodes.iter().find(|(id, _)| id.0 == 0).expect("root").1;
            assert_eq!(
                root.children(),
                &[
                    A11yNodeId(A11Y_PROJECTS),
                    A11yNodeId(A11Y_NAV_GROUP),
                    A11yNodeId(A11Y_CONTENT_GROUP)
                ]
            );
            let tab = &tree
                .nodes
                .iter()
                .find(|(id, _)| id.0 == A11Y_NAV_BASE + index as u64)
                .expect("tab")
                .1;
            assert_eq!(tab.is_selected(), Some(true));
            let status = &tree
                .nodes
                .iter()
                .find(|(id, _)| id.0 == A11Y_STATUS_NODE)
                .expect("status")
                .1;
            assert_eq!(status.live(), Some(accesskit::Live::Polite));
            assert_eq!(tree.focus, A11yNodeId(0));
        }
    }
    #[test]
    fn layers_expose_selection_level_and_focus() {
        let doc = designer_core::sample_document();
        let page = &doc.pages[0];
        let selected = page.nodes[0].id;
        let mut state = snapshot(Screen::Design);
        state.page = Some(page);
        state.selection = Some(selected);
        state.focus = A11yNodeId(A11Y_LAYER_BASE + selected.0);
        let tree = build_accessibility_tree(state);
        let layer = &tree
            .nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .expect("layer")
            .1;
        assert_eq!(layer.is_selected(), Some(true));
        assert_eq!(layer.level(), Some(1));
    }
}
