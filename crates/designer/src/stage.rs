//! Edits made on what the canvas shows, kept where they belong.
//!
//! The canvas can show a moment of the animation or a state of the prototype.
//! Gestures start from what is seen, so their results are turned here into
//! keys or into changes of the state. What is not animated is changed in the
//! design itself.

use designer_core::{
    Animation, NodeId, Operation, Page, PaintValue, Property, PrototypeStateId, Sequence,
    SequenceId,
};

use crate::timeline::Channel;

/// Where the track seen for a channel at a moment is: in a sequence, or in
/// the page itself. The sequence being edited goes first.
pub(crate) fn track_owner(
    animation: &Animation,
    active: Option<SequenceId>,
    time_ms: u32,
    node: NodeId,
    channel: Channel,
) -> Option<Option<SequenceId>> {
    /// The last one that applies is the one seen.
    fn last(
        sequences: &[Sequence],
        time_ms: u32,
        has: &impl Fn(Option<SequenceId>) -> bool,
    ) -> Option<SequenceId> {
        sequences.iter().rev().find_map(|sequence| {
            let local = time_ms.checked_sub(sequence.offset_ms)?;
            let local = local.min(sequence.duration_ms);
            last(&sequence.children, local, has)
                .or_else(|| has(Some(sequence.id)).then_some(sequence.id))
        })
    }
    let has =
        |sequence| (channel.keys(animation, sequence, node)).is_some_and(|keys| !keys.is_empty());
    if active.is_some() && has(active) {
        return Some(active);
    }
    last(&animation.sequences, time_ms, &has)
        .map(Some)
        .or(has(None).then_some(None))
}

/// Whether anything of a page changes with time.
pub(crate) fn moves(animation: &Animation) -> bool {
    !(animation.tracks.is_empty()
        && animation.morph_tracks.is_empty()
        && animation.paint_tracks.is_empty()
        && animation.sequences.is_empty())
}

/// How much a layer is turned at a moment to face its route, on top of its
/// own turn.
pub(crate) fn facing(page: &Page, time_ms: u32, node: NodeId) -> f64 {
    fn look_away(sequences: &mut [Sequence], node: NodeId) -> bool {
        sequences.iter_mut().fold(false, |any, sequence| {
            let own = still(&mut sequence.routes, node);
            look_away(&mut sequence.children, node) || own || any
        })
    }
    fn still(routes: &mut [designer_core::Route], node: NodeId) -> bool {
        let mut own = routes
            .iter_mut()
            .filter(|route| route.node == node && route.faces);
        own.next()
            .is_some_and(|route| std::mem::take(&mut route.faces))
    }
    let mut plain = page.clone();
    let animation = &mut plain.animation;
    let faces = still(&mut animation.routes, node);
    if !(look_away(&mut animation.sequences, node) || faces) {
        return 0.0;
    }
    let turn = |page: &Page| {
        page.at_time(time_ms)
            .node(node)
            .map_or(0.0, |own| own.rotation)
    };
    turn(page) - turn(&plain)
}

/// Turn the operations of a gesture on `shown`, a moment of `page`, into keys
/// for what is animated and changes of the design for the rest.
pub(crate) fn at_moment(
    page: &Page,
    shown: &Page,
    operations: Vec<Operation>,
    animated: impl Fn(NodeId, Channel) -> bool,
    key: impl Fn(NodeId, Property, f64) -> Option<Operation>,
    paint_key: impl Fn(NodeId, PaintValue) -> Option<Operation>,
    facing: impl Fn(NodeId) -> f64,
) -> Vec<Operation> {
    let mut kept = Vec::new();
    for mut operation in operations {
        if let Some((node, value)) = painted(&operation)
            && animated(node, Channel::Paint(value.part()))
        {
            let seen = shown
                .node(node)
                .map(|seen| PaintValue::of(seen, value.part()));
            if seen.as_ref() != Some(&value) {
                kept.extend(paint_key(node, value));
            }
            continue;
        }
        // Its own turn is without the one its route gives it.
        let mut own = None;
        if let Operation::SetRotation { node, rotation, .. } = &mut operation {
            let route = facing(*node);
            *rotation -= route;
            own = shown.node(*node).map(|seen| seen.rotation - route);
        }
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
            Operation::SetCornerRadius {
                node,
                corner_radius,
                ..
            } => (*node, vec![(Property::Radius, corner_radius)]),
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
        // A place that moves in both directions gets its two keys, as the
        // route goes through places.
        let across = [Property::X, Property::Y];
        let whole = matches!(operation_moves(&values, seen), Some(true))
            && (across.iter()).all(|own| animated(node, Channel::Property(*own)));
        for (property, value) in values {
            let base = crate::timeline::value(base, property);
            let seen = own.unwrap_or_else(|| crate::timeline::value(seen, property));
            if animated(node, Channel::Property(property)) {
                let place = whole && across.contains(&property);
                if place || *value != seen {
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

/// Whether some of these values takes the layer to another place. Nothing if
/// none is of its place.
fn operation_moves(values: &[(Property, &mut f64)], seen: &designer_core::Node) -> Option<bool> {
    (values.iter())
        .filter(|(property, _)| matches!(property, Property::X | Property::Y))
        .map(|(property, value)| **value != crate::timeline::value(seen, *property))
        .reduce(|a, b| a || b)
}

/// The part of the look an operation gives a layer, as it would end.
fn painted(operation: &Operation) -> Option<(NodeId, PaintValue)> {
    Some(match operation {
        Operation::SetFill { node, fill, .. } => {
            let (color, gradient) = (*fill, None);
            (*node, PaintValue::Fill { color, gradient })
        }
        Operation::SetGradient { node, gradient, .. } => {
            let color = Some(gradient.first_color());
            let gradient = Some(gradient.clone());
            (*node, PaintValue::Fill { color, gradient })
        }
        Operation::SetStroke { node, stroke, .. } => {
            (*node, PaintValue::Stroke { stroke: *stroke })
        }
        Operation::SetEffects { node, effects, .. } => {
            let effects = effects.clone();
            (*node, PaintValue::Effects { effects })
        }
        _ => return None,
    })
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
                | Operation::SetGradient { .. }
                | Operation::SetStroke { .. }
                | Operation::SetEffects { .. }
                | Operation::SetCornerRadius { .. }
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
            |node, channel| track_owner(&page.animation, None, 500, node, channel).is_some();
        let write = |_, _, value| Some(key(500, value));
        let kept = at_moment(
            page,
            &shown,
            moved(page, id, seen.translated(10.0, 5.0)),
            animated,
            write,
            |_, _| None,
            |_| 0.0,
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
        assert!(
            at_moment(
                page,
                &shown,
                moved(page, id, seen),
                animated,
                write,
                |_, _| None,
                |_| 0.0
            )
            .is_empty()
        );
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
            paint_tracks: Vec::new(),
            routes: Vec::new(),
            children,
        };
        let inner = sequence(2, 100, vec![track()], Vec::new());
        let animation = Animation {
            tracks: vec![track()],
            sequences: vec![sequence(1, 500, Vec::new(), vec![inner])],
            ..Animation::default()
        };
        let owner = |active, time| {
            track_owner(
                &animation,
                active,
                time,
                node,
                Channel::Property(Property::X),
            )
        };
        // Before the nested one starts, the page's own is seen.
        assert_eq!(owner(Some(SequenceId(1)), 599), Some(None));
        assert_eq!(owner(Some(SequenceId(1)), 600), Some(Some(SequenceId(2))));
        assert_eq!(owner(None, 600), Some(Some(SequenceId(2))));
        assert_eq!(
            track_owner(&animation, None, 600, node, Channel::Property(Property::Y)),
            None
        );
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

    #[test]
    fn the_look_goes_to_a_key_or_to_the_state() {
        use designer_core::{Color, Effect, EffectKind, PaintPart, Stroke};
        let document = sample_document();
        let page = &document.pages[0];
        let id = page.nodes[0].id;
        let color = Color::rgb(1, 2, 3);
        let stroke = Some(Stroke {
            color,
            ..crate::inspector::DEFAULT_STROKE
        });
        let effects = vec![Effect::new(EffectKind::DropShadow)];
        let look = vec![
            Operation::SetFill {
                page: page.id,
                node: id,
                fill: Some(color),
            },
            Operation::SetStroke {
                page: page.id,
                node: id,
                stroke,
            },
            Operation::SetEffects {
                page: page.id,
                node: id,
                effects: effects.clone(),
            },
        ];
        // Only the fill has keys: the others change the design.
        let animated = |_, channel| channel == Channel::Paint(PaintPart::Fill);
        let key = |node, value| {
            Some(Operation::SetPaintKeyframe {
                page: page.id,
                sequence: None,
                node,
                time_ms: 300,
                value,
                easing: Easing::Linear,
            })
        };
        let kept = at_moment(
            page,
            page,
            look.clone(),
            animated,
            |_, _, _| None,
            key,
            |_| 0.0,
        );
        let value = PaintValue::Fill {
            color: Some(color),
            gradient: None,
        };
        assert_eq!(kept[0], key(id, value).unwrap());
        assert_eq!(kept[1..], look[1..]);
        // In a state everything belongs to it, and the design stays.
        let mut document = document.clone();
        let state = PrototypeStateId(7);
        document.pages[0].prototype.states.push(PrototypeState {
            id: state,
            name: "Encima".into(),
            overrides: Vec::new(),
        });
        let changes = in_state(&document.pages[0], state, look);
        let after = document.transact(&changes).unwrap().0;
        let shown = after.pages[0].in_prototype_state(state).unwrap();
        let seen = shown.node(id).unwrap();
        assert_eq!((seen.fill, seen.stroke), (Some(color), stroke));
        assert_eq!(seen.effects, effects);
        assert_eq!(after.pages[0].nodes, document.pages[0].nodes);
    }

    #[test]
    fn the_turn_of_a_route_is_not_given_to_the_layer() {
        use designer_core::Route;
        let mut document = sample_document();
        document.pages[0].animation = Animation::default();
        let (page, node) = (document.pages[0].id, document.pages[0].nodes[0].id);
        let key = |property, time_ms, value| Operation::SetKeyframe {
            page,
            node,
            property,
            time_ms,
            value,
            easing: Easing::Linear,
        };
        let turn = |rotation| Operation::SetRotation {
            page,
            node,
            rotation,
        };
        let operations = [
            key(Property::X, 0, 0.0),
            key(Property::Y, 0, 0.0),
            key(Property::X, 1000, 100.0),
            key(Property::Y, 1000, 100.0),
            turn(10.0),
        ];
        let mut document = document.transact(&operations).unwrap().0;
        assert_eq!(facing(&document.pages[0], 500, node), 0.0);
        document.pages[0].animation.routes.push(Route {
            node,
            bends: Vec::new(),
            faces: true,
        });
        let page = &document.pages[0];
        assert!((facing(page, 500, node) - 45.0).abs() < 1.0e-9);
        let shown = page.at_time(500);
        assert!((shown.node(node).unwrap().rotation - 55.0).abs() < 1.0e-9);
        let kept = at_moment(
            page,
            &shown,
            vec![turn(65.0)],
            |_, _| false,
            |_, _, _| None,
            |_, _| None,
            |node| facing(page, 500, node),
        );
        let [Operation::SetRotation { rotation, .. }] = kept[..] else {
            panic!("{kept:?}");
        };
        assert!((rotation - 20.0).abs() < 1.0e-9);
    }
}
