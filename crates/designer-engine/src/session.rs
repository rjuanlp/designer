//! An open document with its history and file.

use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
#[derive(Debug)]
struct DocumentLock {
    file: File,
    path: PathBuf,
}
impl DocumentLock {
    fn acquire(path: &Path, document_path: &Path) -> Result<Self, DsgError> {
        let mut name = path.as_os_str().to_owned();
        name.push(".lock");
        let path = PathBuf::from(name);
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        file.try_lock().map_err(|error| match error {
            std::fs::TryLockError::WouldBlock => DsgError::Locked {
                path: document_path.to_owned(),
            },
            std::fs::TryLockError::Error(error) => DsgError::Io(error),
        })?;
        file.set_len(0)?;
        writeln!(file, "{}", std::process::id())?;
        Ok(Self { file, path })
    }
}
impl Drop for DocumentLock {
    fn drop(&mut self) {
        // Keep the OS lock held during best-effort removal.
        #[cfg(windows)]
        let _ = std::fs::remove_file(&self.path);
        let _ = &self.path;
        let _ = &self.file;
    }
}
fn normalized_path(path: &Path) -> Result<PathBuf, DsgError> {
    if path.exists() {
        return Ok(path.canonicalize()?);
    }
    let absolute = std::path::absolute(path)?;
    let parent = absolute
        .parent()
        .ok_or_else(|| std::io::Error::other("missing parent"))?
        .canonicalize()?;
    Ok(parent.join(
        absolute
            .file_name()
            .ok_or_else(|| std::io::Error::other("missing file name"))?,
    ))
}

use designer_core::{CommandError, Document, ModelError, NodeId, Operation};

use crate::dsg::{self, DsgError};

/// Most transactions that can be undone. Older ones are forgotten.
pub const MAX_HISTORY: usize = 200;

/// Text layout supplied by the host; core never measures glyphs.
pub trait TextMeasurer: Send + Sync {
    /// Size of laid-out text. Width is supplied for wrapping modes.
    fn measure(
        &self,
        content: &str,
        style: &designer_core::TextStyle,
        max_width: Option<f64>,
    ) -> (f64, f64);
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("current", &self.current)
            .field("revision", &self.revision)
            .finish_non_exhaustive()
    }
}

/// A document state together with an identity that survives undo and redo,
/// so "is this what was saved?" does not need a deep comparison.
#[derive(Clone, Debug)]
struct State {
    id: u64,
    document: Document,
    /// What was done to get here.
    step: Step,
}

/// What a transaction did, to tell it from the others in the history.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// The serialized name of its first operation; empty for the document as
    /// it was opened or replaced.
    pub operation: &'static str,
    /// The name of the first layer it changed, if any.
    pub layer: Option<String>,
}

/// An open document: current state, undo/redo history and its file.
///
/// Every change goes through [`Session::apply`], which commits a whole
/// transaction or nothing. Each committed transaction is one undo step.
pub struct Session {
    text_measurer: Option<std::sync::Arc<dyn TextMeasurer>>,
    current: State,
    undo: Vec<State>,
    redo: Vec<State>,
    next_state_id: u64,
    saved_state: Option<u64>,
    revision: u64,
    path: Option<PathBuf>,
    file_lock: Option<DocumentLock>,
}

impl Session {
    /// Install text measurement for subsequent commits.
    pub fn set_text_measurer(&mut self, measurer: std::sync::Arc<dyn TextMeasurer>) {
        self.text_measurer = Some(measurer);
    }
    /// A session for a document that has no file yet. It counts as saved
    /// until it is changed.
    pub fn new(document: Document) -> Self {
        Self {
            text_measurer: None,
            current: State {
                id: 0,
                document,
                step: Step::default(),
            },
            undo: Vec::new(),
            redo: Vec::new(),
            next_state_id: 1,
            saved_state: Some(0),
            revision: 0,
            path: None,
            file_lock: None,
        }
    }

    /// Open a `.dsg` file.
    pub fn open(path: &Path) -> Result<Self, DsgError> {
        let lock = DocumentLock::acquire(&normalized_path(path)?, path)?;
        let mut session = Self::new(dsg::open(path)?);
        session.file_lock = Some(lock);
        session.path = Some(path.to_owned());
        Ok(session)
    }

    /// A session for a document recovered from a snapshot. It starts with
    /// unsaved changes. When `original` can be locked it becomes the file of
    /// the document, so a plain save writes back to it; otherwise the
    /// document has no file and must be saved under a new name.
    pub fn recovered(document: Document, original: Option<&Path>) -> Self {
        let mut session = Self::new(document);
        session.saved_state = None;
        if let Some(path) = original
            && let Ok(lock) = normalized_path(path)
                .and_then(|normalized| DocumentLock::acquire(&normalized, path))
        {
            session.file_lock = Some(lock);
            session.path = Some(path.to_owned());
        }
        session
    }

    /// Reload a path, retaining ownership when reopening the current file.
    pub fn reopen(&mut self, path: &Path) -> Result<Self, DsgError> {
        if self
            .path
            .as_deref()
            .map(normalized_path)
            .transpose()?
            .as_ref()
            == Some(&normalized_path(path)?)
        {
            let mut session = Self::new(dsg::open(path)?);
            session.path = Some(path.to_owned());
            session.file_lock = self.file_lock.take();
            Ok(session.succeeding(self))
        } else {
            Self::open(path).map(|session| session.succeeding(self))
        }
    }

    /// Prepare this session to replace `previous` without changing its document,
    /// saved state, file ownership or undo/redo history.
    /// Its revision is strictly greater than the replaced session's revision,
    /// so requests read from the previous document cannot pass revision checks.
    ///
    /// # Panics
    /// Panics if `previous` has exhausted the revision counter.
    pub fn succeeding(mut self, previous: &Session) -> Self {
        self.text_measurer = previous.text_measurer.clone();
        self.revision = self.revision.max(
            previous
                .revision
                .checked_add(1)
                .expect("session revision exhausted"),
        );
        self
    }

    /// Give this session a revision greater than `others`, without changing
    /// anything else. A request read from any of them can then never pass a
    /// revision check here.
    ///
    /// # Panics
    /// Panics if `others` has exhausted the revision counter.
    pub fn outrank(&mut self, others: u64) {
        self.revision =
            (self.revision).max(others.checked_add(1).expect("session revision exhausted"));
    }

    /// Whether the file of this document is the one at `path`, however it is
    /// written.
    pub fn is_at(&self, path: &Path) -> bool {
        self.path.as_deref().is_some_and(|own| {
            own == path
                || matches!((normalized_path(own), normalized_path(path)), (Ok(own), Ok(path)) if own == path)
        })
    }

    /// The current document.
    pub fn document(&self) -> &Document {
        &self.current.document
    }

    /// Monotonic document revision, counting changes, undo and redo.
    /// It only grows, so an unchanged value means an unchanged document.
    /// Replacements prepared with [`Self::succeeding`] have a strictly greater
    /// revision than the session they replace.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The file this document was opened from or last saved to.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Whether the document differs from what was last saved or opened.
    pub fn is_dirty(&self) -> bool {
        self.saved_state != Some(self.current.id)
    }

    /// Whether [`Self::undo`] would change the document.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether [`Self::redo`] would change the document.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Commit operations as one atomic, undoable transaction.
    ///
    /// Returns the identifiers of the nodes created, changed or deleted. On
    /// error the document and the history are unchanged.
    pub fn apply(&mut self, operations: &[Operation]) -> Result<Vec<NodeId>, CommandError> {
        let mut touched = std::collections::HashSet::new();
        let mut next_id = self.current.document.next_node_id;
        for op in operations {
            match op {
                Operation::AddNode { .. } => {
                    touched.insert(NodeId(next_id));
                    next_id = next_id.saturating_add(1);
                }
                Operation::SetText { node, .. }
                | Operation::SetTextStyle { node, .. }
                | Operation::SetBounds { node, .. } => {
                    touched.insert(*node);
                }
                _ => {}
            }
        }
        let (document, affected) = self.current.document.transact_with(operations, |draft| {
            if let Some(measurer) = &self.text_measurer {
                for page in &mut draft.pages {
                    for id in &touched {
                        // Looking for modification would unshare the page.
                        let is_text = |node: &designer_core::Node| {
                            matches!(node.kind, designer_core::NodeKind::Text { .. })
                        };
                        if !page.node(*id).is_some_and(is_text) {
                            continue;
                        }
                        let Some(node) = page.node_mut(*id) else {
                            continue;
                        };
                        let designer_core::NodeKind::Text { content, style } = &node.kind else {
                            continue;
                        };
                        use designer_core::TextSizing;
                        if style.sizing == TextSizing::Fixed {
                            continue;
                        }
                        let max_width =
                            (style.sizing == TextSizing::AutoHeight).then_some(node.bounds.width);
                        let (w, h) = measurer.measure(content, style, max_width);
                        if w.is_finite() && h.is_finite() {
                            let (was, rotation) = (node.bounds, node.rotation);
                            if style.sizing == TextSizing::AutoWidth {
                                node.bounds.width = w;
                            }
                            node.bounds.height = h;
                            // It grows from its first corner, turned or not.
                            node.bounds = designer_core::turn::resized(was, node.bounds, rotation);
                        }
                    }
                }
            }
        })?;
        if operations
            .iter()
            .all(|op| matches!(op, Operation::AddImageAsset { .. }))
            && document == self.current.document
        {
            return Ok(affected);
        }
        let name = |document: &Document| {
            let id = *affected.first()?;
            let node = document.pages.iter().find_map(|page| page.node(id))?;
            Some(node.name.clone())
        };
        let step = Step {
            operation: operations.first().map_or("", Operation::discriminator),
            // A deleted layer is only in the document before.
            layer: name(&document).or_else(|| name(&self.current.document)),
        };
        self.commit(document, step);
        Ok(affected)
    }

    /// Replace the document as one undoable change.
    pub fn replace_document(&mut self, document: Document) -> Result<(), ModelError> {
        document.validate()?;
        if document == self.current.document {
            return Ok(());
        }
        self.commit(document, Step::default());
        Ok(())
    }

    /// Embed the files of some font families without an undo step: every state
    /// of the history gets them, so undoing does not take them away. A family
    /// that is not valid or does not fit is left out, and its name returned.
    pub fn add_fonts(&mut self, families: &[(String, Vec<Vec<u8>>)]) -> Vec<String> {
        let mut left_out = Vec::new();
        let mut added = false;
        for (family, files) in families {
            let fonts: Result<Vec<_>, _> = (files.iter())
                .map(|data| designer_core::fonts::inspect_font(family, data))
                .collect();
            let states = || self.undo.iter().chain([&self.current]).chain(&self.redo);
            let fits = |fonts: &Vec<_>| {
                states().all(|state| {
                    state.document.fonts.len() + fonts.len() <= designer_core::MAX_FONTS
                })
            };
            let Some(fonts) = fonts.ok().filter(fits) else {
                left_out.push(family.clone());
                continue;
            };
            let states = (self.undo.iter_mut())
                .chain([&mut self.current])
                .chain(&mut self.redo);
            for state in states {
                for (id, font) in &fonts {
                    let known = &mut state.document.fonts;
                    known.entry(id.clone()).or_insert_with(|| font.clone());
                }
            }
            added = true;
        }
        if added {
            // None of them is what the file has any more.
            let states = (self.undo.iter_mut())
                .chain([&mut self.current])
                .chain(&mut self.redo);
            for state in states {
                state.id = self.next_state_id;
                self.next_state_id += 1;
            }
            self.revision += 1;
        }
        left_out
    }

    /// Make a checked document the current one, as one undo step.
    fn commit(&mut self, document: Document, step: Step) {
        let next = State {
            id: self.next_state_id,
            document,
            step,
        };
        self.next_state_id += 1;
        self.undo.push(std::mem::replace(&mut self.current, next));
        if self.undo.len() > MAX_HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.revision += 1;
    }

    /// Go back one transaction. Returns whether anything changed.
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        self.redo
            .push(std::mem::replace(&mut self.current, previous));
        self.revision += 1;
        true
    }

    /// Reapply the transaction that was undone last. Returns whether
    /// anything changed.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(&mut self.current, next));
        self.revision += 1;
        true
    }

    /// Everything done and undone, oldest first, starting with the document
    /// as the history knows it, and the position of the current state.
    pub fn steps(&self) -> (Vec<&Step>, usize) {
        let states = (self.undo.iter())
            .chain([&self.current])
            .chain(self.redo.iter().rev());
        (states.map(|state| &state.step).collect(), self.undo.len())
    }

    /// Undo or redo until the state at this position of [`Self::steps`] is
    /// the current one. Returns whether anything changed.
    pub fn go_to_step(&mut self, step: usize) -> bool {
        let before = self.undo.len();
        while self.undo.len() > step && self.undo() {}
        while self.undo.len() < step && self.redo() {}
        self.undo.len() != before
    }

    /// Save to the current file. Returns `Ok(false)` without writing when
    /// the document has no file yet.
    pub fn save(&mut self) -> Result<bool, DsgError> {
        let Some(path) = self.path.clone() else {
            return Ok(false);
        };
        self.save_as(&path).map(|()| true)
    }

    /// Save to a file and make it the file of this document. On error the
    /// session keeps its previous file and stays unsaved.
    pub fn save_as(&mut self, path: &Path) -> Result<(), DsgError> {
        let normalized = normalized_path(path)?;
        let lock = if self
            .path
            .as_deref()
            .map(normalized_path)
            .transpose()?
            .as_ref()
            == Some(&normalized)
        {
            None
        } else {
            Some(DocumentLock::acquire(&normalized, path)?)
        };
        dsg::save(&self.current.document, path)?;
        if let Some(lock) = lock {
            self.file_lock = Some(lock);
        }
        self.path = Some(path.to_owned());
        self.saved_state = Some(self.current.id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use designer_core::{Color, NodeKind, PageId, Rect};

    use super::*;

    fn add(x: f64) -> Operation {
        Operation::AddNode {
            page: PageId(1),
            parent: None,
            name: "n".into(),
            kind: NodeKind::Ellipse,
            bounds: Rect::new(x, 0.0, 10.0, 10.0),
            fill: Some(Color::rgb(1, 2, 3)),
        }
    }

    fn count(session: &Session) -> usize {
        session.document().pages[0].nodes.len()
    }

    #[test]
    fn the_history_names_its_steps_and_goes_to_any() {
        let mut session = Session::new(Document::empty("x"));
        for x in [0.0, 9.0, 20.0] {
            session.apply(&[add(x)]).expect("edit");
        }
        let (page, node) = (PageId(1), session.document().pages[0].nodes[0].id);
        session
            .apply(&[Operation::DeleteNode { page, node }])
            .expect("edit");
        let (steps, current) = session.steps();
        let names: Vec<_> = steps.iter().map(|step| step.operation).collect();
        assert_eq!(
            names,
            ["", "add_node", "add_node", "add_node", "delete_node"]
        );
        assert_eq!(steps[4].layer.as_deref(), Some("n"));
        assert_eq!(current, 4);

        assert!(session.go_to_step(1));
        assert_eq!((count(&session), session.steps().1), (1, 1));
        assert_eq!(session.steps().0.len(), 5, "what was undone is still there");
        assert!(session.go_to_step(3) && !session.go_to_step(3));
        assert_eq!(count(&session), 3);
        // Past the end it stops at the last one.
        assert!(session.go_to_step(99));
        assert_eq!((count(&session), session.steps().1), (2, 4));
    }

    #[test]
    fn fonts_are_added_to_the_whole_history_and_have_to_be_saved() {
        let mut session = Session::new(Document::empty("x"));
        session.apply(&[add(0.0)]).expect("edit");
        session.apply(&[add(9.0)]).expect("edit");
        session.undo();
        session.saved_state = Some(session.current.id);
        let revision = session.revision();
        let font = |tag: u8| vec![0, 1, 0, 0, tag];
        let many = (0..=255).map(font).collect();
        let left = session.add_fonts(&[
            ("Inter".into(), vec![font(1), font(2)]),
            ("Bad".into(), vec![b"<html>".to_vec()]),
            ("Many".into(), many),
        ]);
        assert_eq!(left, ["Bad", "Many"]);
        assert!(session.is_dirty() && session.revision() > revision);
        for step in [Session::undo, Session::redo, Session::redo] {
            assert!(step(&mut session));
            assert_eq!(session.document().fonts.len(), 2);
            assert!(session.is_dirty());
        }
        assert_eq!(count(&session), 2);
        let revision = session.revision();
        assert_eq!(session.add_fonts(&[("Bad".into(), vec![vec![]])]), ["Bad"]);
        assert_eq!(session.revision(), revision);
    }

    #[test]
    fn a_session_shown_again_outranks_the_others_and_keeps_its_state() {
        let mut session = Session::new(Document::empty("x"));
        session.apply(&[add(0.0)]).expect("edit");
        let clean = Session::new(Document::empty("y"));
        session.outrank(7);
        assert_eq!(session.revision(), 8);
        // One that is ahead already stays there.
        session.outrank(3);
        assert_eq!(session.revision(), 8);
        assert!(session.is_dirty() && session.can_undo() && !clean.is_dirty());
        assert!(session.undo() && !session.is_dirty());
    }

    #[test]
    fn a_file_is_recognized_however_its_path_is_written() {
        let dir = std::env::temp_dir().join(format!("designer-is-at-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("in")).expect("a folder");
        let path = dir.join("a.dsg");
        let mut session = Session::new(Document::empty("x"));
        assert!(!session.is_at(&path));
        session.save_as(&path).expect("saved");
        assert!(session.is_at(&path));
        assert!(session.is_at(&dir.join("in").join("..").join("a.dsg")));
        assert!(!session.is_at(&dir.join("b.dsg")));
        drop(session);
        std::fs::remove_dir_all(dir).expect("removable");
    }

    #[test]
    fn replacement_revisions_reject_requests_from_previous_documents() {
        use crate::bridge::{SessionRequest, execute_session_request};

        for edits in [0, 3] {
            let mut previous = Session::new(Document::empty("previous"));
            for index in 0..edits {
                previous.apply(&[add(f64::from(index))]).expect("edit");
            }
            let mut replacement =
                Session::new(Document::empty("replacement")).succeeding(&previous);
            let revision = replacement.revision();
            assert!(revision > previous.revision());
            assert!(!replacement.is_dirty());
            assert!(!replacement.can_undo() && !replacement.can_redo());
            let request = |expected_revision| SessionRequest::ApplyTransaction {
                expected_revision,
                operations: vec![add(0.0)],
            };
            let error = execute_session_request(&mut replacement, request(previous.revision()))
                .expect_err("old document revision must conflict");
            assert!(error.contains("revision conflict"));
            assert_eq!(replacement.revision(), revision);
            assert_eq!(count(&replacement), 0);
            execute_session_request(&mut replacement, request(revision)).expect("current revision");
            assert!(replacement.is_dirty() && replacement.can_undo());
            assert!(replacement.undo());
            assert!(!replacement.is_dirty());
        }
    }

    #[test]
    fn undo_and_redo_walk_the_history() {
        let mut session = Session::new(Document::empty("t"));
        assert!(!session.can_undo() && !session.undo() && !session.redo());
        assert_eq!(session.apply(&[add(0.0)]).expect("valid"), [NodeId(1)]);
        session.apply(&[add(1.0), add(2.0)]).expect("valid");
        assert_eq!((count(&session), session.revision()), (3, 2));

        // One transaction is one step, however many operations it has.
        assert!(session.undo());
        assert_eq!(count(&session), 1);
        assert!(session.undo());
        assert_eq!(session.document(), &Document::empty("t"));
        assert!(!session.undo());

        assert!(session.redo() && session.redo() && !session.redo());
        assert_eq!((count(&session), session.revision()), (3, 6));
    }

    #[test]
    fn a_new_change_discards_the_redo_branch_and_errors_change_nothing() {
        let mut session = Session::new(Document::empty("t"));
        session.apply(&[add(0.0)]).expect("valid");
        session.undo();
        session.apply(&[add(5.0)]).expect("valid");
        assert!(!session.can_redo());

        let before = session.document().clone();
        let revision = session.revision();
        assert!(session.apply(&[add(f64::NAN)]).is_err());
        assert_eq!(session.document(), &before);
        assert_eq!(session.revision(), revision);
        assert!(session.undo() && !session.undo());
    }

    #[test]
    fn replacing_a_document_is_validated_atomic_and_undoable() {
        let mut session = Session::new(Document::empty("before"));
        session
            .replace_document(Document::empty("after"))
            .expect("valid replacement");
        assert_eq!(session.document().name, "after");
        assert_eq!(session.revision(), 1);
        assert!(session.undo());
        assert_eq!(session.document().name, "before");
        assert!(session.redo());
        assert_eq!(session.document().name, "after");

        let before = session.document().clone();
        let revision = session.revision();
        let mut invalid = Document::empty("invalid");
        invalid.pages.clear();
        assert!(session.replace_document(invalid).is_err());
        assert_eq!(session.document(), &before);
        assert_eq!(session.revision(), revision);
    }

    #[test]
    fn dirty_follows_the_saved_state_through_undo_and_redo() {
        let directory = std::env::temp_dir().join(format!("dsg-session-{}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("temporary directory");
        let path = directory.join("dirty.dsg");

        let mut session = Session::new(Document::empty("t"));
        assert!(!session.is_dirty());
        assert!(!session.save().expect("no file is not an error"));
        session.apply(&[add(0.0)]).expect("valid");
        assert!(session.is_dirty());
        session.save_as(&path).expect("saves");
        assert!(!session.is_dirty() && session.path() == Some(path.as_path()));

        session.apply(&[add(1.0)]).expect("valid");
        assert!(session.is_dirty());
        session.undo();
        assert!(!session.is_dirty(), "back at the saved state");
        session.undo();
        assert!(session.is_dirty(), "before the saved state");
        session.redo();
        assert!(!session.is_dirty());

        assert!(matches!(Session::open(&path), Err(DsgError::Locked { .. })));
        let document = session.document().clone();
        drop(session);
        let reopened = Session::open(&path).expect("opens");
        assert_eq!(reopened.document(), &document);
        assert!(!reopened.is_dirty() && !reopened.can_undo());
        drop(reopened);
        std::fs::remove_dir_all(&directory).expect("cleanup");
    }

    #[test]
    fn locks_preserve_sessions_and_repeated_saves_accept_stale_sidecars() {
        let directory = std::env::temp_dir().join(format!("dsg-locks-{}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("directory");
        let a = directory.join("a.dsg");
        let b = directory.join("b.dsg");
        std::fs::write(directory.join("a.dsg.lock"), "stale PID").expect("stale sidecar");
        let mut first = Session::new(Document::empty("first"));
        first.save_as(&a).expect("stale sidecar does not block");
        first.save().expect("own save");
        first.save_as(&a).expect("own save as");
        let mut second = Session::new(Document::empty("second"));
        second.save_as(&b).expect("second file");
        let before = std::fs::read(&a).expect("bytes");
        assert!(matches!(second.save_as(&a), Err(DsgError::Locked { .. })));
        assert_eq!(std::fs::read(&a).expect("bytes"), before);
        assert_eq!(second.path(), Some(b.as_path()));
        assert_eq!(first.path(), Some(a.as_path()));
        assert_eq!(second.document().name, "second");
        assert_eq!(first.document().name, "first");
        assert!(matches!(Session::open(&a), Err(DsgError::Locked { .. })));
        drop(first);
        let reopened = Session::open(&a).expect("released lock");
        drop(reopened);
        drop(second);
        std::fs::remove_dir_all(directory).expect("cleanup");
    }

    #[test]
    fn history_is_bounded() {
        let mut session = Session::new(Document::empty("t"));
        for index in 0..MAX_HISTORY + 5 {
            session.apply(&[add(index as f64)]).expect("valid");
        }
        let mut undone = 0;
        while session.undo() {
            undone += 1;
        }
        assert_eq!(undone, MAX_HISTORY);
        assert_eq!(count(&session), 5);
    }

    #[test]
    fn reopening_own_path_reloads_and_retains_lock() {
        let path = std::env::temp_dir().join(format!("reload-{}.dsg", std::process::id()));
        let mut session = Session::new(Document::empty("saved"));
        session.save_as(&path).expect("save");
        session.apply(&[add(0.0)]).expect("edit");
        let previous_revision = session.revision();
        session = session.reopen(&path).expect("reload own file");
        assert!(session.revision() > previous_revision);
        assert_eq!(count(&session), 0);
        assert!(!session.is_dirty());
        let error = Session::open(&path).expect_err("still locked");
        assert!(matches!(error, DsgError::Locked { path: ref p } if p == &path));
        drop(session);
        drop(Session::open(&path).expect("released"));
        std::fs::remove_file(path).expect("cleanup");
    }

    #[test]
    fn a_recovered_session_is_unsaved_and_writes_back_only_when_it_can_lock() {
        let path = std::env::temp_dir().join(format!("recovered-{}.dsg", std::process::id()));
        let mut owner = Session::new(Document::empty("owner"));
        owner.save_as(&path).expect("save");
        let mut document = Document::empty("recovered");
        document.name = "recovered".into();

        // Another session holds the file: the recovered one has no file.
        let blocked = Session::recovered(document.clone(), Some(&path));
        assert!(blocked.is_dirty());
        assert_eq!(blocked.path(), None);

        drop(owner);
        let mut recovered = Session::recovered(document, Some(&path));
        assert!(recovered.is_dirty());
        assert_eq!(recovered.path(), Some(path.as_path()));
        assert!(recovered.save().expect("saved"));
        assert!(!recovered.is_dirty());
        assert_eq!(dsg::open(&path).expect("read").name, "recovered");
        drop(recovered);
        std::fs::remove_file(path).expect("cleanup");
    }
}
