//! The workspaces: what each window had open, so it can be opened again.
//!
//! They are kept as versioned JSON next to the preferences, and only name
//! files: taking one off the list never touches them. A list that cannot be
//! read is put aside instead of being written over, and one from a newer
//! version is left alone.

use std::{
    io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::{
    dsg::write_atomic,
    preferences::{WindowSize, same_file},
};

/// File name inside the data directory.
pub const FILE_NAME: &str = "workspaces.json";
/// Where a list that could not be read is put aside.
pub const DAMAGED_FILE_NAME: &str = "workspaces.damaged.json";
/// Schema version written by this build.
pub const VERSION: u32 = 1;
/// Most workspaces without a name remembered. Those with one always are.
pub const MAX_UNNAMED: usize = 20;

/// Identity of a workspace, never used again after it is removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WorkspaceId(pub u64);

/// What a window has open.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    /// Its identity.
    pub id: WorkspaceId,
    /// The name given by the user, if any.
    #[serde(default)]
    pub name: Option<String>,
    /// The files of its projects, in the order of their tabs. A project
    /// without a file is not here: only recovery can bring it back.
    #[serde(default)]
    pub files: Vec<PathBuf>,
    /// Which of the files was shown.
    #[serde(default)]
    pub active: usize,
    /// Size of its window.
    #[serde(default)]
    pub size: Option<WindowSize>,
    /// When it was last used, in milliseconds since the Unix epoch.
    #[serde(default)]
    pub used_unix_ms: u64,
}

impl Workspace {
    /// A workspace with nothing open.
    pub fn new(id: WorkspaceId) -> Self {
        Self {
            id,
            name: None,
            files: Vec::new(),
            active: 0,
            size: None,
            used_unix_ms: 0,
        }
    }

    /// Whether there is nothing to come back to.
    pub fn is_empty(&self) -> bool {
        self.name.is_none() && self.files.is_empty()
    }

    /// When it was last used.
    pub fn used(&self) -> SystemTime {
        UNIX_EPOCH + std::time::Duration::from_millis(self.used_unix_ms)
    }

    /// Whether both have the same files, in any order.
    fn holds_the_same(&self, other: &Self) -> bool {
        let within = |one: &Self, all: &Self| {
            (one.files.iter()).all(|file| all.files.iter().any(|own| same_file(own, file)))
        };
        within(self, other) && within(other, self)
    }
}

/// The list as it is stored.
#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    #[serde(default)]
    workspaces: Vec<Workspace>,
}

/// The workspaces, the last used first.
#[derive(Debug, Default)]
pub struct Workspaces {
    items: Vec<Workspace>,
    last_id: u64,
    /// The file is of a newer version and must stay as it is.
    read_only: bool,
}

impl Workspaces {
    /// Path of the list inside `data_dir`.
    pub fn path(data_dir: &Path) -> PathBuf {
        data_dir.join(FILE_NAME)
    }

    /// Read the list stored in `data_dir`. Never fails: a problem is told next
    /// to an empty list.
    pub fn load(data_dir: &Path) -> (Self, Option<String>) {
        let bytes = match std::fs::read(Self::path(data_dir)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Default::default(),
            Err(error) => {
                // It may be readable later, so it is not written over.
                let list = Self {
                    read_only: true,
                    ..Self::default()
                };
                return (list, Some(error.to_string()));
            }
        };
        // Its version is read first: the rest may have changed.
        #[derive(Deserialize)]
        struct Version {
            version: u32,
        }
        let newer = serde_json::from_slice::<Version>(&bytes)
            .ok()
            .filter(|stored| stored.version > VERSION);
        if let Some(Version { version }) = newer {
            let list = Self {
                read_only: true,
                ..Self::default()
            };
            let problem = format!("workspaces version {version} is newer than {VERSION}");
            return (list, Some(problem));
        }
        match serde_json::from_slice::<Stored>(&bytes) {
            Ok(stored) => (Self::clean(stored.workspaces), None),
            Err(error) => {
                let aside = data_dir.join(DAMAGED_FILE_NAME);
                let kept = std::fs::rename(Self::path(data_dir), aside);
                let list = Self {
                    read_only: kept.is_err(),
                    ..Self::default()
                };
                (list, Some(error.to_string()))
            }
        }
    }

    /// Keep only what makes sense of a list written by hand or by accident.
    fn clean(stored: Vec<Workspace>) -> Self {
        let mut list = Self::default();
        for mut workspace in stored {
            workspace.name = workspace.name.and_then(|name| clean_name(&name));
            workspace.active = (workspace.active).min(workspace.files.len().saturating_sub(1));
            workspace.size = workspace.size.filter(|size| {
                let fine = |side: f32| side.is_finite() && side > 0.0;
                fine(size.width) && fine(size.height)
            });
            if !workspace.is_empty() && list.get(workspace.id).is_none() {
                list.last_id = list.last_id.max(workspace.id.0);
                list.items.push(workspace);
            }
        }
        (list.items).sort_by_key(|workspace| std::cmp::Reverse(workspace.used_unix_ms));
        list
    }

    /// Write the list to `data_dir`, replacing the previous one atomically.
    pub fn save(&self, data_dir: &Path) -> io::Result<()> {
        if self.read_only {
            return Ok(());
        }
        std::fs::create_dir_all(data_dir)?;
        let stored = Stored {
            version: VERSION,
            workspaces: self.items.clone(),
        };
        let mut bytes = serde_json::to_vec_pretty(&stored).map_err(io::Error::other)?;
        bytes.push(b'\n');
        write_atomic(&Self::path(data_dir), &bytes)
    }

    /// An identity that no workspace has had.
    pub fn new_id(&mut self) -> WorkspaceId {
        self.last_id += 1;
        WorkspaceId(self.last_id)
    }

    /// Every workspace, the last used first.
    pub fn iter(&self) -> impl Iterator<Item = &Workspace> {
        self.items.iter()
    }

    /// One of them.
    pub fn get(&self, id: WorkspaceId) -> Option<&Workspace> {
        self.items.iter().find(|workspace| workspace.id == id)
    }

    /// Keep what a window has open now. Returns whether anything changed.
    ///
    /// `open` are the workspaces that have a window. The others without a name
    /// give way to this one when they had the same files, and the oldest of
    /// them when there are too many.
    pub fn put(&mut self, mut workspace: Workspace, open: &[WorkspaceId]) -> bool {
        workspace.active = (workspace.active).min(workspace.files.len().saturating_sub(1));
        let place = self.items.iter().position(|own| own.id == workspace.id);
        if place.is_some_and(|place| self.items[place] == workspace) {
            return false;
        }
        if let Some(place) = place {
            self.items.remove(place);
        }
        if workspace.is_empty() {
            return place.is_some();
        }
        self.last_id = self.last_id.max(workspace.id.0);
        self.items.retain(|own| {
            own.name.is_some() || open.contains(&own.id) || !own.holds_the_same(&workspace)
        });
        let place = (self.items.iter())
            .position(|own| own.used_unix_ms <= workspace.used_unix_ms)
            .unwrap_or(self.items.len());
        self.items.insert(place, workspace);
        let mut unnamed = 0;
        self.items.retain(|own| {
            unnamed += usize::from(own.name.is_none());
            own.name.is_some() || unnamed <= MAX_UNNAMED || open.contains(&own.id)
        });
        true
    }

    /// Give a workspace a name, or none if it is blank.
    pub fn rename(&mut self, id: WorkspaceId, name: &str) {
        if let Some(own) = self.items.iter_mut().find(|own| own.id == id) {
            own.name = clean_name(name);
        }
        self.items.retain(|own| !own.is_empty());
    }

    /// Take a workspace off the list. Its files stay where they are.
    pub fn remove(&mut self, id: WorkspaceId) {
        self.items.retain(|own| own.id != id);
    }
}

/// A name in one line without blanks around it, if anything is left.
fn clean_name(name: &str) -> Option<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}

/// This moment, in milliseconds since the Unix epoch.
pub fn now_unix_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let name = format!("designer-workspaces-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("created");
        dir
    }

    fn with(id: u64, files: &[&str], used: u64) -> Workspace {
        Workspace {
            files: files.iter().map(PathBuf::from).collect(),
            used_unix_ms: used,
            ..Workspace::new(WorkspaceId(id))
        }
    }

    fn ids(list: &Workspaces) -> Vec<u64> {
        list.iter().map(|workspace| workspace.id.0).collect()
    }

    #[test]
    fn the_list_comes_back_as_it_was_with_the_last_used_first() {
        let dir = scratch("round-trip");
        let mut list = Workspaces::default();
        let mut bank = with(1, &["b.dsg", "a.dsg", "c.dsg"], 10);
        bank.active = 2;
        bank.size = Some(WindowSize {
            width: 1280.0,
            height: 800.0,
        });
        assert!(list.put(bank.clone(), &[]));
        assert!(!list.put(bank.clone(), &[]), "nothing changed");
        list.put(with(2, &["d.dsg"], 20), &[]);
        list.rename(WorkspaceId(1), "  Banco \n móvil ");
        list.save(&dir).expect("saved");
        let (read, problem) = Workspaces::load(&dir);
        assert!(problem.is_none());
        assert_eq!(ids(&read), [2, 1]);
        bank.name = Some("Banco móvil".into());
        assert_eq!(read.get(WorkspaceId(1)), Some(&bank));
        std::fs::remove_dir_all(&dir).expect("cleaned");
    }

    #[test]
    fn a_damaged_list_is_put_aside_and_a_newer_one_is_left_alone() {
        let dir = scratch("damaged");
        let path = Workspaces::path(&dir);
        std::fs::write(&path, b"{\"version\":1,\"workspaces\":[{").expect("written");
        let (mut list, problem) = Workspaces::load(&dir);
        assert!(problem.is_some() && list.iter().next().is_none());
        assert!(dir.join(DAMAGED_FILE_NAME).exists());
        list.put(with(1, &["a.dsg"], 1), &[]);
        list.save(&dir).expect("saved");
        assert_eq!(ids(&Workspaces::load(&dir).0), [1]);

        let newer = br#"{"version":9,"workspaces":"another shape"}"#;
        std::fs::write(&path, newer).expect("written");
        let (mut list, problem) = Workspaces::load(&dir);
        assert!(problem.expect("told").contains("newer"));
        list.put(with(1, &["a.dsg"], 1), &[]);
        list.save(&dir).expect("nothing to do");
        assert_eq!(std::fs::read(&path).expect("read"), newer);
        std::fs::remove_dir_all(&dir).expect("cleaned");
    }

    #[test]
    fn what_makes_no_sense_is_cleaned() {
        let mut lost = with(3, &["a.dsg"], 5);
        lost.active = 40;
        lost.size = Some(WindowSize {
            width: f32::NAN,
            height: 10.0,
        });
        let empty = with(4, &[], 6);
        let list = Workspaces::clean(vec![lost, empty, with(3, &["b.dsg"], 9)]);
        assert_eq!(ids(&list), [3]);
        let kept = list.get(WorkspaceId(3)).expect("kept");
        assert_eq!((kept.active, kept.size), (0, None));
    }

    #[test]
    fn identities_are_never_used_again() {
        let mut list = Workspaces::default();
        let first = list.new_id();
        list.put(with(first.0, &["a.dsg"], 1), &[]);
        list.remove(first);
        assert_ne!(list.new_id(), first);
        let mut list = Workspaces::clean(vec![with(7, &["a.dsg"], 1)]);
        assert_eq!(list.new_id(), WorkspaceId(8));
    }

    #[test]
    fn those_without_a_name_do_not_pile_up() {
        let mut list = Workspaces::default();
        let mut named = with(1, &["x.dsg"], 0);
        named.name = Some("Banco".into());
        list.put(named, &[]);
        list.put(with(2, &["old.dsg"], 1), &[]);
        for index in 0..40 {
            let file = format!("{index}.dsg");
            list.put(with(10 + index, &[&file], 10 + index), &[WorkspaceId(2)]);
        }
        let kept = ids(&list);
        // The one with a name and the one that is open stay.
        assert!(kept.contains(&1) && kept.contains(&2));
        assert_eq!(kept.len(), MAX_UNNAMED + 2);
        // The same files in another window take the place of the old ones,
        // unless those are still open.
        list.put(with(90, &["39.dsg"], 90), &[]);
        assert!(!ids(&list).contains(&49) && ids(&list).contains(&90));
        list.put(with(91, &["39.dsg"], 91), &[WorkspaceId(90)]);
        assert!(ids(&list).contains(&90));
    }

    #[test]
    fn an_empty_window_without_a_name_is_not_kept() {
        let mut list = Workspaces::default();
        assert!(!list.put(with(1, &[], 1), &[]));
        list.put(with(1, &["a.dsg"], 1), &[]);
        assert!(list.put(with(1, &[], 2), &[]));
        assert_eq!(list.iter().count(), 0);
        // With a name it is, even empty.
        list.put(with(2, &["a.dsg"], 3), &[]);
        list.rename(WorkspaceId(2), "Banco");
        let mut closed = with(2, &[], 4);
        closed.name = Some("Banco".into());
        list.put(closed, &[]);
        assert_eq!(ids(&list), [2]);
        list.rename(WorkspaceId(2), " ");
        assert_eq!(list.iter().count(), 0);
    }
}
