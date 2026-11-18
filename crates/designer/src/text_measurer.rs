//! Thread-safe engine adapter for the canvas layout implementation.
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct CanvasTextMeasurer(Mutex<designer_render::RenderContext>);

impl designer_engine::TextMeasurer for CanvasTextMeasurer {
    fn measure(
        &self,
        content: &str,
        style: &designer_core::TextStyle,
        max_width: Option<f64>,
    ) -> (f64, f64) {
        let mut context = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        designer_render::text::measure(&mut context, content, style, max_width)
    }
}

pub(crate) fn register(session: &mut designer_engine::Session) {
    session.set_text_measurer(Arc::new(CanvasTextMeasurer::default()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use designer_engine::TextMeasurer;

    #[test]
    fn adapter_matches_canvas_measurement() {
        let adapter = CanvasTextMeasurer::default();
        let mut context = designer_render::RenderContext::default();
        for content in [
            "",
            "Hello canvas",
            "Wrap this paragraph over several lines.",
        ] {
            for width in [None, Some(40.0)] {
                let style = designer_core::TextStyle::default();
                assert_eq!(
                    adapter.measure(content, &style, width),
                    designer_render::text::measure(&mut context, content, &style, width)
                );
            }
        }
    }
}
