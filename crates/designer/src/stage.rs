//! Edits made on what the canvas shows, kept where they belong.
//!
//! The canvas can show a moment of the animation or a state of the prototype.
//! Gestures start from what is seen, so their results are turned here into
//! keys or into changes of the state. What is not animated is changed in the
//! design itself.

use designer_core::{
    Animation, NodeId, Operation, Page, Property, PrototypeStateId, Sequence, SequenceId,
};

/// Where the track seen for a property at a moment is: in a sequence, or in
/// the page itself. The sequence being edited goes first.
pub(crate) fn track_owner(
    animation: &Animation,
    active: Option<SequenceId>,
    time_ms: u32,
    node: NodeId,
    property: Property,
) -> Option<Option<SequenceId>> {
    /// The last one that applies is the one seen.
    fn last(
        sequences: &[Sequence],
        time_ms: u32,
        node: NodeId,
        property: Property,
    ) -> Option<SequenceId> {
        sequences.iter().rev().find_map(|sequence| {
            let local = time_ms.checked_sub(sequence.offset_ms)?;
            let local = local.min(sequence.duration_ms);
            last(&sequence.children, local, node, property).or_else(|| {
                let track = sequence.track(node, property)?;
                (!track.keys.is_empty()).then_some(sequence.id)
            })
        })
    }
    let own = active
        .and_then(|id| animation.sequence(id))
        .and_then(|sequence| sequence.track(node, property))
        .is_some_and(|track| !track.keys.is_empty());
    if own {
        return Some(active);
    }
    let whole = animation
        .track(node, property)
        .is_some_and(|track| !track.keys.is_empty());
    last(&animation.sequences, time_ms, node, property)
        .map(Some)
        .or(whole.then_some(None))
}

/// Whether anything of a page changes with time.
pub(crate) fn moves(animation: &Animation) -> bool {
    !(animation.tracks.is_empty()
        && animation.morph_tracks.is_empty()
        && animation.sequences.is_empty())
}

/// Turn the operations of a gesture on `shown`, a moment of `page`, into keys
/// for what is animated and changes of the design for the rest.
pub(crate) fn at_moment(
    page: &Page,
    shown: &Page,
    operations: Vec<Operation>,
    animated: impl Fn(NodeId, Property) -> bool,
    key: impl Fn(NodeId, Property, f64) -> Option<Operation>,
) -> Vec<Operation> {
    let mut kept = Vec::new();
    for mut operation in operations {
        let (node, values): (_, Vec<(Property, &mut f64)>) = match &mut operation {
            Operation::SetBounds { node, bounds, .. } => (
                *node,
                vec![
                    (Property::X, &mut bounds.x),
                    (Property::Y, &mut bounds.y),
                    (Property::Width, &mut bounds.width),
                    (Property::Height, &mut bounds.height),
                ],
            ),
            Operation::SetRotation { node, rotation, .. } => {
                (*node, vec![(Property::Rotation, rotation)])
            }
            Operation::SetOpacity { node, opacity, .. } => {
                (*node, vec![(Property::Opacity, opacity)])
            }
            _ => {
                kept.push(operation);
                continue;
            }
        };
        let (Some(base), Some(seen)) = (page.node(node), shown.node(node)) else {
            kept.push(operation);
            continue;
        };
        let mut still = false;
        for (property, value) in values {
            let base = crate::timeline::value(base, property);
            if animated(node, property) {
                if *value != crate::timeline::value(seen, property) {
                    kept.extend(key(node, property, *value));
                }
                *value = base;
            }
            still |= *value != base;
        }
        if still {
            kept.push(operation);
        }
    }
    kept
}

/// Turn the operations of a gesture on a state of the prototype into one that
/// changes that state only.
pub(crate) fn in_state(
    page: &Page,
    state: PrototypeStateId,
    operations: Vec<Operation>,
) -> Vec<Operation> {
    let mut changed = page.clone();
    let mut last = None;
    for operation in operations {
        // Anything else would change the design of every state.
        let belongs = matches!(
            operation,
            Operation::SetBounds { .. }
                | Operation::SetRotation { .. }
                | Operation::SetOpacity { .. }
                | Operation::SetFill { .. }
                | Operation::SetVisible { .. }
        );
        if !belongs {
            continue;
        }
        let next = crate::inspector::state_operation(&changed, state, operation, false);
        if let Ok(next @ Operation::SetPrototype { .. }) = next {
            if let Operation::SetPrototype { prototype, .. } = &next {
                changed.prototype = prototype.clone();
            }
            last = Some(next);
        }
    }
    last.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use designer_core::{Easing, INITIAL_STATE, PrototypeState, Rect, sample_document};

    fn moved(page: &Page, node: NodeId, bounds: Rect) -> Vec<Operation> {
        vec![Operation::SetBounds {
            page: page.id,
            node,
            bounds,
        }]
    }

    #[test]
    fn moving_at_a_moment_keys_what_is_animated_and_changes_the_rest() {
        let mut document = sample_document();
        document.pages[0].animation = Animation::default();
        let (page, id) = (document.pages[0].id, document.pages[0].nodes[0].id);
        let key = |time_ms, value| Operation::SetKeyframe {
            page,
            node: id,
            property: Property::X,
            time_ms,
            value,
            easing: Easing::Linear,
        };
        let document = document.transact(&[key(0, 0.0), key(1000, 100.0)]).unwrap();
        let page = &document.0.pages[0];
        let shown = page.at_time(500);
        let seen = shown.node(id).unwrap().bounds;
        assert_eq!(seen.x, 50.0);
        let animated =
            |node, property| track_owner(&page.animation, None, 500, node, property).is_some();
        let write = |_, _, value| Some(key(500, value));
        let kept = at_moment(
            page,
            &shown,
            moved(page, id, seen.translated(10.0, 5.0)),
            animated,
            write,
        );
        let base = page.node(id).unwrap().bounds;
        assert_eq!(
            kept,
            [
                key(500, 60.0),
                moved(page, id, base.translated(0.0, 5.0)).remove(0)
            ]
        );
        // What stays where it was seen leaves no key.
        assert!(at_moment(page, &shown, moved(page, id, seen), animated, write).is_empty());
    }

    #[test]
    fn the_track_seen_is_the_one_that_gets_the_key() {
        use designer_core::{Keyframe, Track};
        let node = NodeId(3);
        let track = || Track {
            node,
            property: Property::X,
            keys: vec![Keyframe {
                time_ms: 0,
                value: 1.0,
                easing: Easing::Linear,
            }],
        };
        let sequence = |id, offset_ms, tracks, children| Sequence {
            id: SequenceId(id),
            name: String::new(),
            offset_ms,
            duration_ms: 400,
            tracks,
            morph_tracks: Vec::new(),
            children,
        };
        let inner = sequence(2, 100, vec![track()], Vec::new());
        let animation = Animation {
            tracks: vec![track()],
            sequences: vec![sequence(1, 500, Vec::new(), vec![inner])],
            ..Animation::default()
        };
        let owner = |active, time| track_owner(&animation, active, time, node, Property::X);
        // Before the nested one starts, the page's own is seen.
        assert_eq!(owner(Some(SequenceId(1)), 599), Some(None));
        assert_eq!(owner(Some(SequenceId(1)), 600), Some(Some(SequenceId(2))));
        assert_eq!(owner(None, 600), Some(Some(SequenceId(2))));
        assert_eq!(track_owner(&animation, None, 600, node, Property::Y), None);
    }

    #[test]
    fn moving_in_a_state_changes_only_that_state() {
        let mut page = sample_document().pages[0].clone();
        let state = PrototypeStateId(7);
        page.prototype.states.push(PrototypeState {
            id: state,
            name: "Hover".into(),
            overrides: Vec::new(),
        });
        let ids = [page.nodes[0].id, page.nodes[1].id];
        let to = Rect::new(1.0, 2.0, 30.0, 40.0);
        let operations = ids.iter().flat_map(|id| moved(&page, *id, to)).collect();
        let kept = in_state(&page, state, operations);
        let [Operation::SetPrototype { prototype, .. }] = &kept[..] else {
            panic!("one change of the prototype: {kept:?}");
        };
        let changes = &prototype.state(state).unwrap().overrides;
        assert_eq!(changes.len(), 2);
        assert!(changes.iter().all(|change| change.bounds == Some(to)));
        assert!(prototype.state(INITIAL_STATE).unwrap().overrides.is_empty());
    }
}
