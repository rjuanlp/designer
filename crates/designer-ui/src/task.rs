//! Work that waits: on the interface thread, on others, and for a time.

use std::{
    cell::RefCell,
    future::Future,
    ops::{Deref, DerefMut},
    pin::Pin,
    rc::Weak,
    sync::{Arc, Mutex, mpsc},
    task::{Poll, Waker},
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result};

use crate::{App, AppContext, Context, Entity, Window};

type Runnable = async_task::Runnable;

/// Runs the futures of the interface thread, which the event loop drives.
#[derive(Clone)]
pub(crate) struct Tasks {
    ready: mpsc::Sender<Runnable>,
    wake: Arc<dyn Fn() + Send + Sync>,
    timers: Arc<Mutex<Vec<(Instant, Waker)>>>,
}

impl Tasks {
    pub(crate) fn new(wake: impl Fn() + Send + Sync + 'static) -> (Self, mpsc::Receiver<Runnable>) {
        let (ready, queue) = mpsc::channel();
        let tasks = Self {
            ready,
            wake: Arc::new(wake),
            timers: Arc::default(),
        };
        (tasks, queue)
    }

    pub(crate) fn spawn<R: 'static>(&self, future: impl Future<Output = R> + 'static) -> Task<R> {
        let (ready, wake) = (self.ready.clone(), self.wake.clone());
        let (runnable, task) = async_task::spawn_local(future, move |runnable| {
            // Without a program left there is nothing to do.
            if ready.send(runnable).is_ok() {
                wake();
            }
        });
        runnable.schedule();
        Task(State::Running(task))
    }

    /// Wake what waited until now. Returns when the next one is due.
    pub(crate) fn wake_due(&self) -> Option<Instant> {
        let now = Instant::now();
        let mut timers = self.timers.lock().ok()?;
        let due: Vec<_> = timers.extract_if(.., |(at, _)| *at <= now).collect();
        let next = timers.iter().map(|(at, _)| *at).min();
        drop(timers);
        for (_, waker) in due {
            waker.wake();
        }
        next
    }
}

enum State<T> {
    Ready(Option<T>),
    Running(async_task::Task<T>),
}

/// Work going on. Dropping it stops the work.
#[must_use]
pub struct Task<T>(State<T>);

impl<T> Task<T> {
    /// Something already done.
    pub fn ready(value: T) -> Self {
        Self(State::Ready(Some(value)))
    }
    /// Let it go on by itself.
    pub fn detach(self) {
        if let State::Running(task) = self.0 {
            task.detach();
        }
    }
}

impl<T: Unpin> Future for Task<T> {
    type Output = T;
    fn poll(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<T> {
        match &mut self.0 {
            State::Ready(value) => Poll::Ready(value.take().expect("a task ends once")),
            State::Running(task) => Pin::new(task).poll(cx),
        }
    }
}

/// Runs work outside the interface thread, and waits.
#[derive(Clone)]
pub struct BackgroundExecutor(pub(crate) Tasks);

impl BackgroundExecutor {
    /// Do something on another thread.
    pub fn spawn<R: Send + 'static>(
        &self,
        future: impl Future<Output = R> + Send + 'static,
    ) -> Task<R> {
        // Few and long, so each one gets a thread instead of a place in line.
        let (runnable, task) = async_task::spawn(future, |runnable: Runnable| {
            std::thread::spawn(move || runnable.run());
        });
        runnable.schedule();
        Task(State::Running(task))
    }
    /// Something that ends after a while. It must be awaited on the
    /// interface thread.
    pub fn timer(&self, duration: Duration) -> impl Future<Output = ()> + use<> {
        let (at, tasks) = (Instant::now() + duration, self.0.clone());
        std::future::poll_fn(move |cx| {
            if Instant::now() >= at {
                return Poll::Ready(());
            }
            if let Ok(mut timers) = tasks.timers.lock() {
                timers.push((at, cx.waker().clone()));
            }
            Poll::Pending
        })
    }
}

/// The program, from work that waits. It may have ended meanwhile.
#[derive(Clone)]
pub struct AsyncApp {
    pub(crate) app: Weak<RefCell<App>>,
    pub(crate) tasks: Tasks,
}

impl AsyncApp {
    fn with<R>(&self, f: impl FnOnce(&mut App) -> R) -> Result<R> {
        let app = self.app.upgrade().context("the program ended")?;
        let mut app = app.try_borrow_mut().context("the program is busy")?;
        Ok(f(&mut app))
    }
    /// Use the program.
    pub fn update<R>(&self, f: impl FnOnce(&mut App) -> R) -> Result<R> {
        self.with(f)
    }
    /// Runs work outside the interface thread.
    pub fn background_executor(&self) -> BackgroundExecutor {
        BackgroundExecutor(self.tasks.clone())
    }
    /// Do something on another thread.
    pub fn background_spawn<R: Send + 'static>(
        &self,
        future: impl Future<Output = R> + Send + 'static,
    ) -> Task<R> {
        self.background_executor().spawn(future)
    }
}

impl AppContext for AsyncApp {
    type Result<T> = Result<T>;
    fn new<T: 'static>(&mut self, build: impl FnOnce(&mut Context<T>) -> T) -> Result<Entity<T>> {
        self.with(|app| app.new(build))
    }
    fn update_entity<T: 'static, R>(
        &mut self,
        entity: &Entity<T>,
        update: impl FnOnce(&mut T, &mut Context<T>) -> R,
    ) -> Result<R> {
        self.with(|app| app.update_entity(entity, update))
    }
}

/// The program and one of its windows, from work that waits.
#[derive(Clone)]
pub struct AsyncWindowContext {
    pub(crate) app: AsyncApp,
    pub(crate) window: Weak<RefCell<Window>>,
}

impl AsyncWindowContext {
    /// Use the window.
    pub fn update<R>(&mut self, f: impl FnOnce(&mut Window, &mut App) -> R) -> Result<R> {
        let window = self.window.upgrade().context("the window closed")?;
        let mut window = window.try_borrow_mut().context("the window is busy")?;
        self.app.with(|app| f(&mut window, app))
    }
}

impl Deref for AsyncWindowContext {
    type Target = AsyncApp;
    fn deref(&self) -> &AsyncApp {
        &self.app
    }
}
impl DerefMut for AsyncWindowContext {
    fn deref_mut(&mut self) -> &mut AsyncApp {
        &mut self.app
    }
}
impl AppContext for AsyncWindowContext {
    type Result<T> = Result<T>;
    fn new<T: 'static>(&mut self, build: impl FnOnce(&mut Context<T>) -> T) -> Result<Entity<T>> {
        self.app.new(build)
    }
    fn update_entity<T: 'static, R>(
        &mut self,
        entity: &Entity<T>,
        update: impl FnOnce(&mut T, &mut Context<T>) -> R,
    ) -> Result<R> {
        self.app.update_entity(entity, update)
    }
}

/// Joins the two ways in which a change may not happen: the entity is gone,
/// or the program is.
pub trait Flatten<T> {
    /// One result.
    fn flatten(self) -> Result<T>;
}
impl<T> Flatten<T> for Result<Result<T>> {
    fn flatten(self) -> Result<T> {
        self?
    }
}
impl<T> Flatten<T> for Result<T> {
    fn flatten(self) -> Result<T> {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};

    fn run(queue: &mpsc::Receiver<Runnable>, wait: Duration) {
        while let Ok(runnable) = queue.recv_timeout(wait) {
            runnable.run();
        }
    }

    #[test]
    fn work_goes_to_another_thread_and_back_and_stops_when_dropped() {
        let (tasks, queue) = Tasks::new(|| ());
        let (seen, here) = (Rc::new(Cell::new(0)), std::thread::current().id());
        let result = seen.clone();
        let other = BackgroundExecutor(tasks.clone());
        tasks
            .spawn(async move {
                let there = other.spawn(async { std::thread::current().id() }).await;
                assert!(there != here && std::thread::current().id() == here);
                result.set(1);
            })
            .detach();
        let result = seen.clone();
        drop(tasks.spawn(async move { result.set(2) }));
        run(&queue, Duration::from_millis(300));
        assert_eq!(seen.get(), 1);
    }

    #[test]
    fn a_timer_ends_only_after_its_time() {
        let (tasks, queue) = Tasks::new(|| ());
        let done = Rc::new(Cell::new(false));
        let (result, timer) = (
            done.clone(),
            BackgroundExecutor(tasks.clone()).timer(Duration::from_millis(30)),
        );
        tasks
            .spawn(async move {
                timer.await;
                result.set(true);
            })
            .detach();
        run(&queue, Duration::ZERO);
        assert!(tasks.wake_due().is_some() && !done.get());
        std::thread::sleep(Duration::from_millis(40));
        assert!(tasks.wake_due().is_none());
        run(&queue, Duration::ZERO);
        assert!(done.get());
    }
}
