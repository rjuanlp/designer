//! Short names of the open projects, for the tabs with little room.

/// Letters kept of each word in the shortest form.
const LETTERS: usize = 3;
/// Letters kept of each word before the name starts to lose them.
const MOST_LETTERS: usize = 12;

/// How a project is told apart from the others that are open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ShortName {
    full: String,
    /// The first word, and the second when another project starts alike.
    words: (String, Option<String>),
    /// Its position among those that would look the same, from the second on.
    number: Option<usize>,
    /// Whether another project has exactly this name.
    twin: bool,
}

fn initials(word: &str) -> String {
    word.chars()
        .take(LETTERS)
        .flat_map(char::to_lowercase)
        .collect()
}

/// The short names of projects, in the same order. The first of those that
/// look the same keeps the plain name, so the order should not depend on
/// where the tabs are.
pub(super) fn short_names<S: AsRef<str>>(names: &[S]) -> Vec<ShortName> {
    let words: Vec<Vec<&str>> = names
        .iter()
        .map(|name| {
            name.as_ref()
                .split(|c: char| !c.is_alphanumeric())
                .filter(|word| !word.is_empty())
                .collect()
        })
        .collect();
    let first = |index: usize| {
        let words = &words[index];
        initials(words.first().copied().unwrap_or("?"))
    };
    let mut short: Vec<ShortName> = Vec::with_capacity(names.len());
    for (index, name) in names.iter().enumerate() {
        let name = name.as_ref();
        let shared = (0..names.len()).any(|other| other != index && first(other) == first(index));
        let own = &words[index];
        let second = own.get(1).filter(|_| shared).map(|&word| word.to_owned());
        let mut found = ShortName {
            full: name.to_owned(),
            words: (own.first().map_or("?", |word| word).to_owned(), second),
            number: None,
            twin: names.iter().filter(|other| other.as_ref() == name).count() > 1,
        };
        let look = found.lines();
        let before = short
            .iter()
            .filter(|other| {
                ShortName {
                    number: None,
                    ..(*other).clone()
                }
                .lines()
                    == look
            })
            .count();
        found.number = (before > 0).then_some(before + 1);
        short.push(found);
    }
    short
}

impl ShortName {
    /// The lines of a square tab: `per` and `hom`.
    pub(super) fn lines(&self) -> (String, Option<String>) {
        let mark = |line: String, last: bool| match self.number.filter(|_| last) {
            Some(number) => format!("{line} {number}"),
            None => line,
        };
        let (first, second) = &self.words;
        (
            mark(initials(first), second.is_none()),
            second.as_deref().map(|word| mark(initials(word), true)),
        )
    }

    /// The longest name for which `fits` holds, or the shortest one:
    /// `Percha payments`, `perch - payme`, … `per - pay`.
    pub(super) fn fitted(&self, fits: impl Fn(&str) -> bool) -> String {
        let whole = match self.number.filter(|_| self.twin) {
            Some(number) => format!("{} {number}", self.full),
            None => self.full.clone(),
        };
        if fits(&whole) {
            return whole;
        }
        let (first, second) = &self.words;
        let cut = |word: &str, letters| word.chars().take(letters).collect::<String>();
        let shown = |letters| {
            let name = match second {
                Some(second) => format!(
                    "{} - {}",
                    cut(first, letters).to_lowercase(),
                    cut(second, letters).to_lowercase()
                ),
                // A single word keeps its capital.
                None => cut(first, letters),
            };
            match self.number {
                Some(number) => format!("{name} {number}"),
                None => name,
            }
        };
        (LETTERS..=MOST_LETTERS)
            .rev()
            .map(shown)
            .find(|name| fits(name))
            .unwrap_or_else(|| shown(LETTERS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(names: &[&str]) -> Vec<String> {
        short_names(names)
            .iter()
            .map(|name| match name.lines() {
                (first, Some(second)) => format!("{first}/{second}"),
                (first, None) => first,
            })
            .collect()
    }

    #[test]
    fn three_letters_and_a_second_word_only_when_needed() {
        assert_eq!(
            lines(&["Percha home", "Percha payments", "Tienda nueva"]),
            ["per/hom", "per/pay", "tie"]
        );
        // A single word has nothing else to show.
        assert_eq!(lines(&["Percha", "Percha home"]), ["per", "per/hom"]);
        assert_eq!(lines(&["percha_home-v2", "Perfil"]), ["per/hom", "per"]);
        assert_eq!(lines(&["Ñandú", "É", "", "…"]), ["ñan", "é", "?", "? 2"]);
    }

    #[test]
    fn names_that_still_look_the_same_are_numbered() {
        assert_eq!(
            lines(&["Percha home", "Percha homepage", "Percha home"]),
            ["per/hom", "per/hom 2", "per/hom 3"]
        );
        assert_eq!(lines(&["Tienda", "Tierra"]), ["tie", "tie 2"]);
    }

    #[test]
    fn long_names_lose_letters_until_the_short_form() {
        let names = short_names(&["Percha payments", "Percha home", "Tienda"]);
        let room = |letters: usize| move |name: &str| name.chars().count() <= letters;
        assert_eq!(names[0].fitted(room(15)), "Percha payments");
        assert_eq!(names[0].fitted(room(14)), "perch - payme");
        assert_eq!(names[0].fitted(room(9)), "per - pay");
        // Never shorter than that.
        assert_eq!(names[0].fitted(room(2)), "per - pay");
        assert_eq!(names[2].fitted(room(4)), "Tien");
        // Every room gives a name that is not longer than the one before.
        let mut last = usize::MAX;
        for letters in (1..20).rev() {
            let length = names[0].fitted(room(letters)).chars().count();
            assert!(length <= last);
            last = length;
        }
    }

    #[test]
    fn whole_names_are_numbered_only_when_equal() {
        let names = short_names(&["Sin título", "Sin título", "Sin titulares"]);
        let whole: Vec<_> = names.iter().map(|name| name.fitted(|_| true)).collect();
        assert_eq!(whole, ["Sin título", "Sin título 2", "Sin titulares"]);
        assert_eq!(names[1].fitted(|_| false), "sin - tít 2");
    }
}
