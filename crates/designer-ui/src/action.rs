//! Commands with a name of their own, and the keys that give them.

use std::{any::Any, rc::Rc};

use crate::{Keystroke, Modifiers, SharedString};

/// A command that an element can answer to.
pub trait Action: Any {
    /// Itself, to find out its type.
    fn as_any(&self) -> &dyn Any;
}

/// Declares commands without values.
#[macro_export]
macro_rules! actions {
    ($namespace:ident, [ $($(#[$doc:meta])* $name:ident),* $(,)? ]) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct $name;
        impl $crate::Action for $name {
            fn as_any(&self) -> &dyn ::std::any::Any {
                self
            }
        }
    )*};
}

/// Turns off a key inside a context.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoAction;
impl Action for NoAction {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The key that gives a command.
#[derive(Clone)]
pub struct KeyBinding {
    modifiers: Modifiers,
    key: SharedString,
    action: Rc<dyn Action>,
    context: Option<SharedString>,
}

impl KeyBinding {
    /// A key such as `ctrl-shift-s`, inside a context or everywhere.
    pub fn new(keys: &str, action: impl Action, context: Option<&str>) -> Self {
        let (modifiers, key) = parse(keys);
        Self {
            modifiers,
            key: key.to_owned().into(),
            action: Rc::new(action),
            context: context.map(|context| context.to_owned().into()),
        }
    }
}

/// The keys held and the one that is pressed. That one may be a hyphen.
fn parse(mut keys: &str) -> (Modifiers, &str) {
    let mut modifiers = Modifiers::default();
    loop {
        let (held, rest) = match keys.split_once('-') {
            Some(("ctrl", rest)) => (&mut modifiers.control, rest),
            Some(("alt", rest)) => (&mut modifiers.alt, rest),
            Some(("shift", rest)) => (&mut modifiers.shift, rest),
            Some(("win", rest)) => (&mut modifiers.platform, rest),
            _ => return (modifiers, keys),
        };
        (*held, keys) = (true, rest);
    }
}

/// Every key with a command.
#[derive(Default)]
pub(crate) struct Keymap(Vec<KeyBinding>);

impl Keymap {
    pub(crate) fn extend(&mut self, bindings: impl IntoIterator<Item = KeyBinding>) {
        self.0.extend(bindings);
    }

    /// The commands of a key, the one to try first at the start. `contexts`
    /// has the names of each place from the focus out. The closest place wins,
    /// and then what was declared last.
    pub(crate) fn commands(
        &self,
        stroke: &Keystroke,
        contexts: &[Vec<SharedString>],
    ) -> Vec<Rc<dyn Action>> {
        let mut found: Vec<_> = (self.0.iter().enumerate())
            .filter(|(_, binding)| {
                binding.modifiers == stroke.modifiers && *binding.key == *stroke.key
            })
            .filter_map(|(order, binding)| {
                let distance = match &binding.context {
                    Some(context) => contexts.iter().position(|names| names.contains(context))?,
                    None => contexts.len(),
                };
                Some((distance, std::cmp::Reverse(order), binding))
            })
            .collect();
        found.sort_by_key(|(distance, order, _)| (*distance, *order));
        found
            .into_iter()
            .map(|(.., binding)| binding.action.clone())
            .take_while(|action| !action.as_any().is::<NoAction>())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    actions!(
        test,
        [
            /// One.
            One,
            /// Another.
            Two
        ]
    );

    fn stroke(keys: &str) -> Keystroke {
        let (modifiers, key) = parse(keys);
        Keystroke {
            modifiers,
            key: key.into(),
            key_char: None,
        }
    }

    #[test]
    fn a_hyphen_and_a_plus_can_be_keys() {
        assert_eq!(parse("ctrl--").1, "-");
        assert_eq!(parse("ctrl-+").1, "+");
        assert_eq!(parse("-").1, "-");
        let (held, key) = parse("ctrl-shift-l");
        assert!(held.control && held.shift && !held.alt && key == "l");
    }

    #[test]
    fn the_closest_context_wins_and_can_turn_a_key_off() {
        let mut keymap = Keymap::default();
        keymap.extend([
            KeyBinding::new("left", One, Some("Tree")),
            KeyBinding::new("left", Two, Some("App")),
            KeyBinding::new("delete", One, Some("App")),
            KeyBinding::new("delete", NoAction, Some("Field")),
        ]);
        let names = |names: &[&'static str]| -> Vec<Vec<SharedString>> {
            names.iter().map(|name| vec![(*name).into()]).collect()
        };
        let tree = keymap.commands(&stroke("left"), &names(&["Tree", "App"]));
        assert!(tree.len() == 2 && tree[0].as_any().is::<One>());
        assert!(tree[1].as_any().is::<Two>());
        let count =
            |keys, places: &[&'static str]| keymap.commands(&stroke(keys), &names(places)).len();
        assert_eq!(count("delete", &["App"]), 1);
        assert_eq!(count("delete", &["Field", "App"]), 0);
        assert_eq!(count("ctrl-delete", &["App"]), 0);
    }
}
