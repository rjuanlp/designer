//! What assistive technology knows of a window.

use super::*;

pub(super) type ActionHandler = Box<dyn Fn(accesskit::ActionRequest) + Send>;

/// The tree that assistive technology reads.
#[derive(Default)]
pub(crate) struct Access {
    nodes: HashMap<accesskit::NodeId, accesskit::Node>,
    last: Option<(
        Option<accesskit::TreeInfo>,
        accesskit::TreeId,
        accesskit::NodeId,
    )>,
    pub(crate) act: Option<ActionHandler>,
    question: Option<Question>,
    /// An answer to the question, and what to do with it.
    pub(crate) answered: Option<(usize, accesskit::Action)>,
}

impl Access {
    pub(super) fn add(&mut self, update: &accesskit::TreeUpdate) {
        self.nodes.extend(update.nodes.iter().cloned());
        let tree = (update.tree.clone()).or_else(|| self.last.take().and_then(|(tree, ..)| tree));
        self.last = Some((tree, update.tree_id, update.focus));
    }
    /// The whole tree, for who begins to read it.
    pub(crate) fn whole(&self) -> Option<accesskit::TreeUpdate> {
        let (tree, tree_id, focus) = self.last.clone()?;
        // Those that are no longer under the root would be an error.
        let mut pending = vec![tree.as_ref()?.root];
        let mut nodes = Vec::new();
        while let Some(id) = pending.pop() {
            if let Some(node) = self.nodes.get(&id) {
                pending.extend(node.children());
                nodes.push((id, node.clone()));
            }
        }
        Some(self.with_question(accesskit::TreeUpdate {
            nodes,
            tree,
            tree_id,
            focus,
        }))
    }
    /// The open question is part of the tree, though the view does not know.
    pub(super) fn with_question(&self, mut update: accesskit::TreeUpdate) -> accesskit::TreeUpdate {
        let root = (self.last.as_ref()).and_then(|(tree, ..)| Some(tree.as_ref()?.root));
        let (Some(root), Some((question, focus))) = (root, &self.question) else {
            return update;
        };
        if update.nodes.iter().all(|(id, _)| *id != root) {
            let node = self.nodes.get(&root).cloned();
            update.nodes.extend(node.map(|node| (root, node)));
        }
        if let Some((_, node)) = update.nodes.iter_mut().find(|(id, _)| *id == root) {
            node.push_child(QUESTION);
            update.nodes.extend(question.iter().cloned());
            update.focus = *focus;
        }
        update
    }
    /// Change the question. Returns what to tell, if it is not the same.
    pub(super) fn ask(&mut self, question: Option<Question>) -> Option<accesskit::TreeUpdate> {
        if self.question == question {
            return None;
        }
        self.question = question;
        let (tree, tree_id, focus) = self.last.clone()?;
        let root = tree.as_ref()?.root;
        let node = self.nodes.get(&root)?.clone();
        Some(self.with_question(accesskit::TreeUpdate {
            nodes: vec![(root, node)],
            tree,
            tree_id,
            focus,
        }))
    }
    /// Someone acts through assistive technology.
    pub(crate) fn act(&mut self, request: accesskit::ActionRequest) {
        let answer = (request.target_node.0).checked_sub(QUESTION.0);
        if let Some(answer) = answer {
            // The first is the question itself.
            if let Some(answer) = answer.checked_sub(1) {
                self.answered = Some((answer as usize, request.action));
            }
        } else if let Some(act) = &self.act {
            act(request);
        }
    }
}

/// The node of a question. Those of its answers follow.
pub(crate) const QUESTION: accesskit::NodeId = accesskit::NodeId(u64::MAX - 0xffff);
/// The nodes of a question, and which has the focus.
pub(crate) type Question = (Vec<(accesskit::NodeId, accesskit::Node)>, accesskit::NodeId);

impl Window {
    /// Answer to assistive technology. The handler runs outside the window.
    pub fn init_accessibility(
        &mut self,
        handler: impl Fn(accesskit::ActionRequest) + Send + 'static,
    ) {
        if let Ok(mut access) = self.access.lock() {
            access.act = Some(Box::new(handler));
        }
    }
    /// Change the tree that assistive technology reads.
    pub fn update_accessibility_tree(&mut self, update: accesskit::TreeUpdate) {
        let update = match self.access.lock() {
            Ok(mut access) => {
                access.add(&update);
                access.with_question(update)
            }
            Err(_) => update,
        };
        self.access_updates.push(update);
    }
}
