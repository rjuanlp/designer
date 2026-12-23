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
    MouseUpEvent, NoAction, Pixels, Render, ScrollDelta, ScrollHandle, ScrollWheelEvent, Window,
    anchored, canvas, div, events::DropEvent, point, prelude::*, px, size, task::Tasks,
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
    window.follow_tip(&mut app);
    window.draw(&mut app);
    assert!(log.take().is_empty() && app.frame_at > Some(Instant::now()));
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
