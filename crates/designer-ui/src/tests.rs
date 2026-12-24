//! Whole windows without a screen: what the user does goes in, and what the
//! elements hear comes out.

use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use crate::{
    AnyView, App, Bounds, ClickEvent, Context, DispatchPhase, ExternalPaths, FocusHandle,
    IntoElement, KeyBinding, KeyDownEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, NoAction, Pixels, Render, ScrollDelta, ScrollHandle,
    ScrollWheelEvent, Window, anchored, canvas, div, events::DropEvent, point, prelude::*, px,
    size, task::Tasks,
};

mod commands {
    crate::actions!(test, [Outer, Inner]);
}
use commands::{Inner, Outer};

type Log = Rc<RefCell<Vec<&'static str>>>;
type Build = dyn Fn(&mut Window, &mut App) -> crate::Div;

struct View(Box<Build>);

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        (self.0)(window, cx)
    }
}

/// A window of 200 by 100 with something inside, already drawn.
fn open(app: &mut App, build: impl Fn(&mut Window, &mut App) -> crate::Div + 'static) -> Window {
    let mut window = Window::new(size(px(200.0), px(100.0)), 1.0);
    window.root = Some(AnyView::from(app.new(|_| View(Box::new(build)))));
    window.draw(app);
    window
}

fn app() -> App {
    App::new_app(Tasks::new(|| ()).0)
}

fn write(log: &Log, what: &'static str) {
    log.borrow_mut().push(what);
}

fn press(window: &mut Window, app: &mut App, key: &str) {
    let event = KeyDownEvent {
        keystroke: Keystroke {
            modifiers: Modifiers::default(),
            key: key.to_owned(),
            key_char: None,
        },
        is_held: false,
    };
    window.dispatch_key(&event, app);
}

fn click(window: &mut Window, app: &mut App, x: f32, y: f32, click_count: usize) {
    let position = point(px(x), px(y));
    window.move_mouse(position);
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    window.dispatch_mouse(
        &MouseDownEvent {
            button,
            position,
            modifiers,
            click_count,
        },
        app,
    );
    window.dispatch_mouse(
        &MouseUpEvent {
            button,
            position,
            modifiers,
            click_count,
        },
        app,
    );
}

#[test]
fn a_command_goes_to_the_closest_element_that_answers() {
    let (mut app, log) = (app(), Log::default());
    app.bind_keys([
        KeyBinding::new("a", Outer, Some("Shell")),
        KeyBinding::new("b", Outer, Some("Shell")),
        KeyBinding::new("b", NoAction, Some("Field")),
        KeyBinding::new("c", Inner, Some("Shell")),
    ]);
    let focus: Vec<FocusHandle> = (0..2).map(|_| app.focus_handle()).collect();
    let (seen, places) = (log.clone(), focus.clone());
    let mut window = open(&mut app, move |_, _| {
        let [a, b, c, d] = [(); 4].map(|()| seen.clone());
        div()
            .key_context("Shell")
            .track_focus(&places[0])
            .on_action(move |_: &Outer, _, _| write(&a, "outer"))
            .on_action(move |_: &Inner, _, _| write(&b, "passed on"))
            .child(
                div()
                    .key_context("Field")
                    .track_focus(&places[1])
                    .on_action(move |_: &Inner, _, cx| {
                        write(&c, "inner");
                        cx.propagate();
                    })
                    .on_key_down(move |_, _, _| write(&d, "key")),
            )
    });
    window.focus(&focus[1]);
    for key in ["a", "b", "c"] {
        press(&mut window, &mut app, key);
    }
    // The field turns `b` off, so it is an ordinary key there.
    assert_eq!(log.take(), ["outer", "key", "inner", "passed on"]);
    assert!(focus[0].contains_focused(&window, &app));
    window.focus(&focus[0]);
    press(&mut window, &mut app, "b");
    assert_eq!(log.take(), ["outer"]);
}

#[test]
fn clicks_know_their_number_and_what_covers_an_element_takes_them() {
    let (mut app, log) = (app(), Log::default());
    let seen = log.clone();
    let mut window = open(&mut app, move |_, _| {
        let (a, b) = (seen.clone(), seen.clone());
        div()
            .size_full()
            .child(
                div()
                    .id("under")
                    .size_full()
                    .on_click(move |event: &ClickEvent, _, _| {
                        write(&a, ["", "one", "two"][event.click_count()]);
                    }),
            )
            .child(
                anchored()
                    .position(point(px(180.0), px(80.0)))
                    .snap_to_window_with_margin(px(4.0))
                    .child(
                        div()
                            .w(px(50.0))
                            .h(px(40.0))
                            .occlude()
                            .on_mouse_down(MouseButton::Left, move |_, _, _| write(&b, "panel")),
                    ),
            )
    });
    click(&mut window, &mut app, 20.0, 20.0, 1);
    click(&mut window, &mut app, 20.0, 20.0, 2);
    // The panel moved to fit: from 146 to 196 and from 56 to 96.
    click(&mut window, &mut app, 147.0, 57.0, 1);
    click(&mut window, &mut app, 144.0, 57.0, 1);
    assert_eq!(log.take(), ["one", "two", "panel", "one"]);
}

#[test]
fn the_wheel_moves_the_content_until_its_end() {
    let mut app = app();
    let handle = ScrollHandle::new();
    let scroll = handle.clone();
    let mut window = open(&mut app, move |_, _| {
        div().size_full().child(
            div()
                .id("list")
                .h(px(60.0))
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .children((0..5).map(|_| div().h(px(30.0)))),
        )
    });
    let turn = |window: &mut Window, app: &mut App, y: f32| {
        window.move_mouse(point(px(10.0), px(10.0)));
        let event = ScrollWheelEvent {
            position: point(px(10.0), px(10.0)),
            delta: ScrollDelta::Pixels(point(px(0.0), px(y))),
            modifiers: Modifiers::default(),
        };
        window.dispatch_mouse(&event, app);
        window.draw(app);
        handle.offset().y
    };
    assert_eq!(turn(&mut window, &mut app, -50.0), px(-50.0));
    assert_eq!(turn(&mut window, &mut app, -500.0), px(-90.0));
    assert_eq!(turn(&mut window, &mut app, 500.0), px(0.0));
}

#[test]
fn an_explanation_waits_for_the_pointer_to_rest() {
    let (mut app, log) = (app(), Log::default());
    let seen = log.clone();
    let mut window = open(&mut app, move |_, _| {
        let seen = seen.clone();
        div().child(div().id("button").size(px(20.0)).tooltip(move |_, cx| {
            write(&seen, "tip");
            cx.new(|_| View(Box::new(|_, _| div().size(px(10.0)))))
                .into()
        }))
    });
    window.move_mouse(point(px(5.0), px(5.0)));
    window.follow_tip();
    window.draw(&mut app);
    assert!(log.take().is_empty() && window.frame_at > Some(Instant::now()));
    std::thread::sleep(Duration::from_millis(520));
    window.draw(&mut app);
    window.draw(&mut app);
    // It is made once.
    assert_eq!(log.take(), ["tip"]);
    window.dismiss_tip();
    window.draw(&mut app);
    assert!(log.take().is_empty());
}

#[test]
fn files_reach_the_element_under_the_pointer() {
    let (mut app, log) = (app(), Log::default());
    let seen = log.clone();
    let mut window = open(&mut app, move |_, _| {
        let seen = seen.clone();
        div().child(
            div()
                .size(px(50.0))
                .on_drop(move |files: &ExternalPaths, _, _| {
                    assert_eq!(files.paths().len(), 2);
                    write(&seen, "files");
                }),
        )
    });
    for x in [10.0, 90.0] {
        window.move_mouse(point(px(x), px(10.0)));
        let files = ExternalPaths(vec!["a.png".into(), "b.png".into()]);
        window.dispatch_mouse(&DropEvent(files), &mut app);
    }
    assert_eq!(log.take(), ["files"]);
}

#[test]
fn asking_for_a_frame_while_drawing_gets_one() {
    let mut app = app();
    let frames = Rc::new(RefCell::new(0));
    let count = frames.clone();
    let mut window = open(&mut app, move |_, _| {
        let count = count.clone();
        div().child(canvas(
            |_, _, _| (),
            move |_: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
                *count.borrow_mut() += 1;
                if *count.borrow() < 2 {
                    window.request_animation_frame();
                }
                window.on_mouse_event(|_: &MouseUpEvent, _: DispatchPhase, _, _| ());
            },
        ))
    });
    assert!(window.dirty);
    window.draw(&mut app);
    assert!(!window.dirty && *frames.borrow() == 2);
}

#[test]
fn a_change_only_draws_the_windows_that_show_it() {
    let mut app = app();
    let [here, there] = [1, 2].map(|number| app.new(|_| number));
    let mut windows = [here.clone(), there.clone()].map(|shown| {
        open(&mut app, move |_, cx| {
            div().child(shown.read(cx).to_string())
        })
    });
    let mut dirty = |app: &mut App| {
        let changed = std::mem::take(&mut app.notified);
        windows.each_mut().map(|window| {
            window.follow_changes(&changed);
            let dirty = window.dirty;
            window.draw(app);
            dirty
        })
    };
    dirty(&mut app);
    assert_eq!(dirty(&mut app), [false, false]);
    here.update(&mut app, |number, cx| {
        *number = 3;
        cx.notify();
    });
    assert_eq!(dirty(&mut app), [true, false]);
    let unseen = app.new(|_| 0);
    unseen.update(&mut app, |_, cx| cx.notify());
    assert_eq!(dirty(&mut app), [false, false]);
    there.update(&mut app, |_, cx| cx.notify());
    assert_eq!(dirty(&mut app), [false, true]);
}

#[test]
fn what_is_left_for_later_waits_for_its_window() {
    let (mut app, log) = (app(), Log::default());
    let mut windows = ["first", "second"].map(|_| open(&mut app, |_, _| div()));
    for (id, window) in windows.iter_mut().enumerate() {
        window.id = id as u64;
    }
    let seen = log.clone();
    windows[1].defer(&mut app, move |window, _| {
        assert_eq!(window.id, 1);
        write(&seen, "second");
    });
    assert!(app.take_later(0).is_empty());
    for later in app.take_later(1) {
        later(&mut windows[1], &mut app);
    }
    assert_eq!(log.take(), ["second"]);
    windows[1].defer(&mut app, |_, _| panic!("it closed"));
    app.window_closed(1);
    assert!(app.take_later(1).is_empty());
}

#[test]
fn the_tab_key_goes_around_the_places_that_want_it() {
    let mut app = app();
    let places: Vec<FocusHandle> = (0..4).map(|_| app.focus_handle()).collect();
    let shown = places.clone();
    let mut window = open(&mut app, move |_, _| {
        let place = |at: usize, index| {
            let handle = shown[at].clone().tab_index(index);
            div().track_focus(&handle.tab_stop(at != 3))
        };
        div().children([place(0, 2), place(1, 0), place(2, 1), place(3, 1)])
    });
    let mut visit = |forward| {
        if forward {
            window.focus_next();
        } else {
            window.focus_prev();
        }
        window.draw(&mut app);
        places.iter().position(|place| place.is_focused(&window))
    };
    assert_eq!([true; 4].map(&mut visit), [1, 2, 0, 1].map(Some));
    assert_eq!([false; 2].map(&mut visit), [0, 2].map(Some));
}

#[test]
fn who_asked_knows_when_the_focus_moves_or_the_window_loses_it() {
    let (mut app, log) = (app(), Log::default());
    let mut window = open(&mut app, |_, _| div());
    let place = app.focus_handle();
    let (seen, id) = (log.clone(), place.id());
    let listening = window.on_focus_change(Box::new(move |before, now, _, _| {
        write(
            &seen,
            match (before == Some(id), now == Some(id)) {
                (false, true) => "in",
                (true, false) => "out",
                _ => "elsewhere",
            },
        );
        true
    }));
    window.active = true;
    window.focus(&place);
    window.draw(&mut app);
    window.draw(&mut app);
    window.active = false;
    window.draw(&mut app);
    window.active = true;
    window.draw(&mut app);
    assert_eq!(log.take(), ["in", "out", "in"]);
    drop(listening);
    window.focus(&app.focus_handle());
    window.draw(&mut app);
    assert!(log.take().is_empty());
}

#[test]
fn a_view_that_leaves_the_window_no_longer_draws_it() {
    let mut app = app();
    let part = app.new(|_| 1);
    let shows = Rc::new(std::cell::Cell::new(true));
    let (inside, seen) = (part.clone(), shows.clone());
    let mut window = open(&mut app, move |_, cx| {
        let text = seen.get().then(|| inside.read(cx).to_string());
        div().children(text)
    });
    let change = |app: &mut App, window: &mut Window| {
        part.update(app, |_, cx| cx.notify());
        window.follow_changes(&std::mem::take(&mut app.notified));
        std::mem::take(&mut window.dirty)
    };
    app.notified.clear();
    assert!(change(&mut app, &mut window));
    shows.set(false);
    window.draw(&mut app);
    assert!(!change(&mut app, &mut window));
}

#[test]
fn a_key_can_ask_where_the_focus_is() {
    let (mut app, log) = (app(), Log::default());
    let [outside, inside] = [app.focus_handle(), app.focus_handle()];
    let (seen, around, within) = (log.clone(), outside.clone(), inside.clone());
    let mut window = open(&mut app, move |_, _| {
        let (seen, holder) = (seen.clone(), around.clone());
        div()
            .track_focus(&around)
            .on_key_down(move |_, window, cx| {
                let known = holder.contains_focused(window, cx);
                write(&seen, if known { "inside" } else { "nowhere" });
            })
            .child(div().track_focus(&within))
    });
    window.focus(&inside);
    window.draw(&mut app);
    press(&mut window, &mut app, "a");
    assert_eq!(log.take(), ["inside"]);
}

#[test]
fn a_drag_is_followed_over_what_covers_the_one_that_follows_it() {
    let (mut app, log) = (app(), Log::default());
    let seen = log.clone();
    let mut window = open(&mut app, move |_, _| {
        let (over, any) = (seen.clone(), seen.clone());
        div()
            .size_full()
            .on_mouse_move(move |_, _, _| write(&over, "over"))
            .on_any_mouse_move(move |_, _, _| write(&any, "any"))
            .child(div().size(px(50.0)).occlude())
    });
    for x in [10.0, 90.0] {
        let position = point(px(x), px(10.0));
        window.move_mouse(position);
        let event = MouseMoveEvent {
            position,
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::default(),
        };
        window.dispatch_mouse(&event, &mut app);
    }
    assert_eq!(log.take(), ["any", "any", "over"]);
}
