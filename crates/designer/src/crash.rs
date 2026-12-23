//! What is written when the application closes because of an error. See
//! [`designer_engine::crash`].
use crate::strings;
use designer_engine::crash::{Left, Watch};
use designer_gpu_bridge as system;
use std::{
    sync::{Mutex, OnceLock},
    time::SystemTime,
};

static WATCH: OnceLock<Watch> = OnceLock::new();
/// The last thing done and the memory it was told with.
static LAST: Mutex<(String, u64)> = Mutex::new((String::new(), 0));
/// Change of memory worth a note, in MB.
const STEP: u64 = 64;

fn clock() -> String {
    let [year, month, day, hour, minute, second] = system::local_time();
    format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

fn memory() -> u64 {
    system::memory_in_use().unwrap_or_default() / (1 << 20)
}

/// Begin to watch this instance.
pub fn watch() {
    let data_dir = designer_engine::identity::data_dir();
    let id = clock().replace([' ', ':'], "-") + &format!("-{}", std::process::id());
    let version = env!("CARGO_PKG_VERSION");
    let engine = if cfg!(feature = "own-engine") {
        "own"
    } else {
        "gpui"
    };
    // Without names of functions, this tells where the others are.
    let about = format!(
        "Designer {version} ({engine}), {}, main at {:p}",
        clock(),
        crate::main as *const ()
    );
    match Watch::start(&data_dir, &id, about) {
        Ok(watch) => drop(WATCH.set(watch)),
        Err(error) => return eprintln!("Errors will not be reported: {error}"),
    }
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |error| {
        if let Some(watch) = WATCH.get() {
            let thread = std::thread::current();
            watch.problem(&format!(
                "{} {} MB, thread {}\n{error}\n{:#}",
                clock(),
                memory(),
                thread.name().unwrap_or("?"),
                std::backtrace::Backtrace::force_capture()
            ));
        }
        usual(error);
    }));
}

/// The application closes normally.
pub fn finish() {
    if let Some(watch) = WATCH.get() {
        watch.finish();
    }
}

/// Note what is being done, when it or the memory changed.
pub fn doing(what: &str) {
    let Some(watch) = WATCH.get() else {
        return;
    };
    let now = memory();
    let Ok(mut last) = LAST.try_lock() else {
        return;
    };
    if last.0 != what || last.1.abs_diff(now) >= STEP {
        *last = (what.to_owned(), now);
        watch.note(format!("{} {now} MB, {what}", clock()));
    }
}

/// Note a warning, unless it is the last one again.
pub fn warned(what: String) {
    static WARNED: Mutex<String> = Mutex::new(String::new());
    let (Some(watch), Ok(mut last)) = (WATCH.get(), WARNED.try_lock()) else {
        return;
    };
    if *last != what {
        watch.note(format!("{} {what}", clock()));
        *last = what;
    }
}

/// What was left the last time, if it did not close normally.
pub fn left() -> Option<Left> {
    let started = SystemTime::now().checked_sub(system::uptime());
    let data_dir = designer_engine::identity::data_dir();
    designer_engine::crash::left(&data_dir, started, strings::closed_without_reason())
}
