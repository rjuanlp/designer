//! The interface's motion: everything enters from the left and brakes, as the
//! logo does, and large moves leave a trail in its colors.
//!
//! Every duration lives here. With animations turned off in Windows, changes
//! are immediate.

use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

use designer_core::Easing;
use designer_ui::{
    App, Bounds, Corners, DispatchPhase, Element, ElementId, GlobalElementId, Hitbox,
    HitboxBehavior, InspectorElementId, IntoElement, LayoutId, MouseMoveEvent, Pixels, Position,
    Style, Window, point, px, relative, rgb, size,
};

/// The background of a hovered control comes in.
pub const HOVER_IN: Duration = Duration::from_millis(140);
/// And goes out.
pub const HOVER_OUT: Duration = Duration::from_millis(180);
/// The mode switcher slides and the header changes color.
pub const MODE: Duration = Duration::from_millis(220);
/// The tabs of the projects and the mark of the one shown move.
pub const TAB: Duration = Duration::from_millis(220);
/// The tool bar reaches the place where it was dropped.
pub const DROP: Duration = Duration::from_millis(220);
/// A window comes in.
pub const OPEN: Duration = Duration::from_millis(240);
/// The canvas flies to what is looked at alone.
pub const FLY: Duration = Duration::from_millis(420);
/// A window goes away.
pub const CLOSE: Duration = Duration::from_millis(100);
/// A new theme sweeps the header.
pub const THEME: Duration = Duration::from_millis(260);
/// The letters of a font take the place of the usual ones.
pub const LETTERS: Duration = Duration::from_millis(260);
/// A window gathers into the tab of what it opened.
pub const GATHER: Duration = Duration::from_millis(560);
/// How far behind each part of the trail follows.
pub const LAG: [Duration; 2] = [Duration::from_millis(40), Duration::from_millis(80)];
/// Distance a window travels when it comes in.
pub const OPEN_DISTANCE: f32 = 24.0;

/// Whether animations are shown.
pub fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(designer_gpu_bridge::animations_enabled)
}

/// A duration, or almost none with animations off.
pub fn duration(wanted: Duration) -> Duration {
    if enabled() {
        wanted
    } else {
        Duration::from_millis(1)
    }
}

/// Fast start, soft stop.
pub fn brake(at: f32) -> f32 {
    curve([0.2, 0.9, 0.25, 1.0], at)
}

/// Slow start, fast middle, soft stop; for what crosses the whole window.
pub fn sweep(at: f32) -> f32 {
    curve([0.7, 0.0, 0.2, 1.0], at)
}

fn curve([x1, y1, x2, y2]: [f64; 4], at: f32) -> f32 {
    let easing = Easing::CubicBezier { x1, y1, x2, y2 };
    easing.progress(f64::from(at.clamp(0.0, 1.0))) as f32
}

/// Progress from 0 to 1 of a part that starts `delay` into an animation of
/// length `total` and lasts `length`.
pub fn part(at: f32, total: Duration, delay: Duration, length: Duration) -> f32 {
    let elapsed = at * total.as_secs_f32() - delay.as_secs_f32();
    (elapsed / length.as_secs_f32()).clamp(0.0, 1.0)
}

/// The span of a control covered by its hover background, as fractions of the
/// width: it comes in from the left and leaves by the right.
fn covered(hovered: bool, elapsed: Duration) -> (f32, f32) {
    let length = duration(if hovered { HOVER_IN } else { HOVER_OUT });
    let at = brake(elapsed.as_secs_f32() / length.as_secs_f32());
    if hovered { (0.0, at) } else { (at, 1.0) }
}

/// The hover background of the control it is placed in, which must be
/// positioned relative. It fills the control and never takes its events.
pub struct Sweep {
    color: u32,
    radius: f32,
}

/// A hover background.
pub fn hover(color: u32, radius: f32) -> Sweep {
    Sweep { color, radius }
}

#[derive(Clone, Copy)]
struct Hover {
    hovered: bool,
    since: Instant,
}

impl IntoElement for Sweep {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Sweep {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some("hover".into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style {
            position: Position::Absolute,
            size: size(relative(1.0), relative(1.0)),
            ..Style::default()
        };
        style.inset.left = px(0.0).into();
        style.inset.top = px(0.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Hitbox {
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        _: &mut App,
    ) {
        let hovered = hitbox.is_hovered(window);
        if let Some(id) = id {
            let state = window.with_element_state(id, |state: Option<Option<Hover>>, _| {
                let mut state = state.flatten();
                if state.map_or(hovered, |state| state.hovered != hovered) {
                    state = Some(Hover {
                        hovered,
                        since: Instant::now(),
                    });
                }
                (state, state)
            });
            if let Some(Hover { hovered, since }) = state {
                let (from, to) = covered(hovered, since.elapsed());
                if to > from {
                    let left = bounds.origin.x + bounds.size.width * from;
                    window.paint_quad(
                        designer_ui::fill(
                            Bounds::new(
                                point(left, bounds.origin.y),
                                size(bounds.size.width * (to - from), bounds.size.height),
                            ),
                            rgb(self.color),
                        )
                        .corner_radii(Corners::all(px(self.radius))),
                    );
                    if from > 0.0 || to < 1.0 {
                        window.request_animation_frame();
                    }
                }
            }
        }
        let view = window.current_view();
        let hitbox = hitbox.clone();
        window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && hitbox.is_hovered(window) != hovered {
                cx.notify(view);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_go_from_start_to_end() {
        for curve in [brake, sweep] {
            assert!(curve(0.0).abs() < 0.001 && (curve(1.0) - 1.0).abs() < 0.001);
            assert!(curve(2.0) <= 1.001);
        }
        assert!(brake(0.3) > 0.6, "it brakes instead of accelerating");
    }

    #[test]
    fn parts_of_a_trail_start_late_and_still_finish() {
        let total = MODE + LAG[1];
        assert_eq!(part(0.0, total, LAG[1], MODE), 0.0);
        assert_eq!(part(1.0, total, LAG[1], MODE), 1.0);
        assert!(part(0.5, total, LAG[1], MODE) < part(0.5, total, LAG[0], MODE));
    }

    #[test]
    fn the_hover_background_enters_and_leaves_rightwards() {
        let half = Duration::from_millis(30);
        let (from, to) = covered(true, half);
        assert!(from == 0.0 && to > 0.0);
        let (from, to) = covered(false, half);
        assert!(from > 0.0 && to == 1.0);
        assert_eq!(covered(true, Duration::from_secs(1)), (0.0, 1.0));
        assert_eq!(covered(false, Duration::from_secs(1)), (1.0, 1.0));
    }
}
