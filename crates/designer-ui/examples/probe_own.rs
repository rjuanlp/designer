//! The probe with Designer's own interface layer.

// GPUI has more fields in some structures than this crate.
#![allow(clippy::needless_update)]

// The application says `gpui` everywhere. This line is the whole change.
extern crate designer_ui as gpui;

include!("probe/shared.rs");

mod host {
    use std::time::{Duration, Instant};

    use designer_core::Page;
    use designer_render::{
        RenderContext,
        document::{CanvasOverlay, ViewTransform, page_scene},
    };
    use gpui::{App, Bounds, Pixels, Window};
    use vello::{Scene, kurbo::Affine, peniko::Fill};

    /// The canvas is one more part of the window.
    #[derive(Default)]
    pub struct CanvasHost {
        context: RenderContext,
        work: (Duration, u32),
    }

    impl CanvasHost {
        pub fn paint(
            &mut self,
            page: &Page,
            view: ViewTransform,
            bounds: Bounds<Pixels>,
            window: &mut Window,
            _: &mut App,
        ) {
            let began = Instant::now();
            let mut scene = Scene::new();
            let color = page.background;
            let scale = window.scale_factor();
            let side = |side: Pixels| f64::from(f32::from(side) * scale);
            scene.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                vello::peniko::Color::from_rgb8(color.r, color.g, color.b),
                None,
                &vello::kurbo::Rect::new(
                    0.0,
                    0.0,
                    side(bounds.size.width),
                    side(bounds.size.height),
                ),
            );
            let overlay = CanvasOverlay::default();
            let content = page_scene(page, view, &overlay, &Default::default(), &mut self.context);
            scene.append(&content, None);
            window.paint_scene(bounds, &scene);
            self.work.0 += began.elapsed();
            self.work.1 += 1;
        }

        pub fn mean_work_ms(&self) -> f64 {
            self.work.0.as_secs_f64() * 1e3 / f64::from(self.work.1.max(1))
        }
    }
}

fn main() {
    app::run("Prueba: motor propio");
}
