//! Reports of the times the application closed because of an error.
//!
//! While it runs, an instance holds an OS lock on `<data_dir>/errors/<id>.running`
//! and writes there the last things it did. A normal close removes the file.
//! An error is written to `<id>.txt` when it happens. At start, a `.running`
//! file whose lock is free was left by an instance that did not close normally:
//! it becomes part of a report, also when nothing was said about the reason.
//! Reports stay on this computer; nothing sends them.

use std::{
    collections::VecDeque,
    fs::{self, File, OpenOptions},
    io::{self, Read as _, Seek as _, Write as _},
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

/// Directory of the reports inside the per-user storage.
pub const DIRECTORY: &str = "errors";
/// Reports kept; the oldest ones go first.
pub const KEPT: usize = 20;
/// Things done last that are remembered.
const NOTES: usize = 16;
/// Errors written by one instance, so that a repeated one does not fill the disk.
const PROBLEMS: usize = 10;

const RUNNING: &str = "running";
const REPORT: &str = "txt";

/// Notes of an instance while it runs.
#[derive(Debug)]
pub struct Watch {
    running: PathBuf,
    report: PathBuf,
    about: String,
    state: Mutex<State>,
}

#[derive(Debug)]
struct State {
    file: Option<File>,
    notes: VecDeque<String>,
    problems: usize,
}

impl Watch {
    /// Begin the notes of an instance. `about` heads its report.
    pub fn start(data_dir: &Path, id: &str, about: String) -> io::Result<Self> {
        let directory = data_dir.join(DIRECTORY);
        fs::create_dir_all(&directory)?;
        let running = directory.join(format!("{id}.{RUNNING}"));
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&running)?;
        file.try_lock().map_err(io::Error::other)?;
        let watch = Self {
            running,
            report: directory.join(format!("{id}.{REPORT}")),
            about,
            state: Mutex::new(State {
                file: Some(file),
                notes: VecDeque::new(),
                problems: 0,
            }),
        };
        watch.note(String::new());
        Ok(watch)
    }

    /// Remember something that was done, unless it is among the last ones.
    pub fn note(&self, line: String) {
        // An error may come while a note is being written.
        let Ok(mut state) = self.state.try_lock() else {
            return;
        };
        if !line.is_empty() {
            state.notes.push_back(line);
            if state.notes.len() > NOTES {
                state.notes.pop_front();
            }
        }
        let text = self.told(&state.notes);
        if let Some(file) = &mut state.file {
            // Without room on the disk there are no notes, and nothing else.
            let _ = file
                .rewind()
                .and_then(|()| file.write_all(text.as_bytes()))
                .and_then(|()| file.set_len(text.len() as u64));
        }
    }

    fn told(&self, notes: &VecDeque<String>) -> String {
        let mut text = format!("{}\n", self.about);
        for note in notes {
            text.push_str(note);
            text.push('\n');
        }
        text
    }

    /// Write an error to the report, with what was done before it.
    pub fn problem(&self, error: &str) {
        let before = match self.state.try_lock() {
            Ok(mut state) => {
                state.problems += 1;
                if state.problems > PROBLEMS {
                    return;
                }
                self.told(&state.notes)
            }
            Err(_) => format!("{}\n", self.about),
        };
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.report);
        if let Ok(mut file) = file {
            let _ = write!(file, "{before}\n{error}\n\n");
            let _ = file.sync_all();
        }
    }

    /// The application closes normally.
    pub fn finish(&self) {
        let mut state = match self.state.lock() {
            Ok(state) => state,
            Err(poisoned) => poisoned.into_inner(),
        };
        if state.file.take().is_some() {
            let _ = fs::remove_file(&self.running);
        }
    }
}

/// What was left by an instance that did not close normally.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    /// The file with what is known.
    pub report: PathBuf,
    /// Whether the error is in it.
    pub known: bool,
}

/// Gather what instances that did not close normally left, and return the
/// last one. `unknown` is written in a report without an error. Those that
/// were running when the computer started, at `started`, say nothing unless
/// their error is known: the computer went off with them.
pub fn left(data_dir: &Path, started: Option<SystemTime>, unknown: &str) -> Option<Left> {
    let directory = data_dir.join(DIRECTORY);
    let mut found: Vec<(SystemTime, Left)> = Vec::new();
    for path in files(&directory, RUNNING) {
        let Some(notes) = abandoned(&path) else {
            continue;
        };
        let when = modified(&path);
        let report = path.with_extension(REPORT);
        let known = report.exists();
        if !known && started.is_some_and(|started| when < started) {
            let _ = fs::remove_file(&path);
            continue;
        }
        let written = known || fs::write(&report, format!("{notes}\n{unknown}\n")).is_ok();
        let _ = fs::remove_file(&path);
        if written {
            found.push((when, Left { report, known }));
        }
    }
    let mut reports = files(&directory, REPORT);
    reports.sort_by_key(|path| std::cmp::Reverse(modified(path)));
    for old in reports.iter().skip(KEPT) {
        let _ = fs::remove_file(old);
    }
    (found.into_iter())
        .max_by_key(|(when, _)| *when)
        .map(|(_, left)| left)
}

/// The notes of an instance that is not running any more.
fn abandoned(path: &Path) -> Option<String> {
    let mut file = OpenOptions::new().read(true).write(true).open(path).ok()?;
    file.try_lock().ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn files(directory: &Path, extension: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    (entries.filter_map(|entry| Some(entry.ok()?.path())))
        .filter(|path| path.extension().is_some_and(|found| found == extension))
        .collect()
}

fn modified(path: &Path) -> SystemTime {
    (fs::metadata(path).and_then(|data| data.modified())).unwrap_or(SystemTime::UNIX_EPOCH)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn folder(name: &str) -> PathBuf {
        let name = format!("designer-errors-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    fn watch(data_dir: &Path, id: &str) -> Watch {
        Watch::start(data_dir, id, format!("about {id}")).expect("a watch")
    }

    #[test]
    fn a_normal_close_leaves_nothing_and_one_running_is_left_alone() {
        let data = folder("closed");
        let closed = watch(&data, "closed");
        closed.note("something".into());
        closed.finish();
        let running = watch(&data, "running");
        assert_eq!(left(&data, None, "?"), None);
        running.note("still here".into());
        assert!(files(&data.join(DIRECTORY), REPORT).is_empty());
    }

    #[test]
    fn an_error_is_told_once_with_what_was_done_before() {
        let data = folder("broken");
        let broken = watch(&data, "broken");
        for step in 0..NOTES + 2 {
            broken.note(format!("step {step}."));
        }
        broken.problem("it broke");
        drop(broken);
        let found = left(&data, Some(SystemTime::now() + Duration::from_secs(9)), "?");
        let found = found.expect("a report");
        assert!(found.known);
        let text = fs::read_to_string(&found.report).expect("the report");
        assert!(text.contains("about broken") && text.contains("it broke"));
        assert!(text.contains("step 17.") && text.contains("step 2."));
        assert!(!text.contains("step 1."));
        assert_eq!(left(&data, None, "?"), None);
    }

    #[test]
    fn a_close_without_an_error_is_told_unless_the_computer_went_off() {
        let data = folder("off");
        drop(watch(&data, "off"));
        let later = SystemTime::now() + Duration::from_secs(9);
        assert_eq!(left(&data, Some(later), "?"), None);
        let gone = watch(&data, "gone");
        gone.note("playing".into());
        drop(gone);
        let earlier = SystemTime::now() - Duration::from_secs(9);
        let found = left(&data, Some(earlier), "no reason").expect("a report");
        assert!(!found.known);
        let text = fs::read_to_string(&found.report).expect("the report");
        assert!(text.contains("playing") && text.contains("no reason"));
    }

    #[test]
    fn errors_and_reports_do_not_pile_up() {
        let data = folder("pile");
        for id in 0..KEPT + 3 {
            let one = watch(&data, &id.to_string());
            for _ in 0..PROBLEMS + 5 {
                one.problem("again");
            }
            let text = fs::read_to_string(&one.report).expect("the report");
            assert_eq!(text.matches("again").count(), PROBLEMS);
        }
        left(&data, None, "?");
        assert_eq!(files(&data.join(DIRECTORY), REPORT).len(), KEPT);
    }
}
