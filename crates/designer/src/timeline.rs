//! Transient playback state; it never mutates the document or its history.

use std::time::Instant;

use designer_core::{Animation, Easing, Node, NodeId, PaintPart, Property, SequenceId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Channel {
    Property(Property),
    /// A fill, an outline or the effects.
    Paint(PaintPart),
    Shape,
}

impl Channel {
    /// Every one, in the order of the rows.
    pub fn all() -> impl Iterator<Item = Self> {
        (Property::ALL.into_iter().map(Self::Property))
            .chain(PaintPart::ALL.into_iter().map(Self::Paint))
            .chain([Self::Shape])
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Property(property) => crate::strings::property_label(property),
            Self::Paint(part) => crate::strings::paint_label(part),
            Self::Shape => crate::strings::shape_channel(),
        }
    }

    /// Its keys for a layer in a sequence, or in the page itself: the time
    /// and the curve of each one. None without a track.
    pub fn keys(
        self,
        animation: &Animation,
        sequence: Option<SequenceId>,
        node: NodeId,
    ) -> Option<Vec<(u32, Easing)>> {
        let sequence = match sequence {
            Some(id) => Some(animation.sequence(id)?),
            None => None,
        };
        match self {
            Self::Property(property) => {
                let track = match sequence {
                    Some(own) => own.track(node, property),
                    None => animation.track(node, property),
                };
                Some((track?.keys.iter().map(|key| (key.time_ms, key.easing))).collect())
            }
            Self::Paint(part) => {
                let tracks = sequence.map_or(&animation.paint_tracks, |own| &own.paint_tracks);
                let track = (tracks.iter()).find(|own| own.node == node && own.part == part);
                Some((track?.keys.iter().map(|key| (key.time_ms, key.easing))).collect())
            }
            Self::Shape => {
                let tracks = sequence.map_or(&animation.morph_tracks, |own| &own.morph_tracks);
                let track = tracks.iter().find(|own| own.node == node);
                Some((track?.keys.iter().map(|key| (key.time_ms, key.easing))).collect())
            }
        }
    }

    pub fn for_selection(self, is_path: bool) -> Self {
        if self == Self::Shape && !is_path {
            Self::Property(Property::X)
        } else {
            self
        }
    }
}

pub(crate) struct Timeline {
    pub time_ms: u32,
    pub channel: Channel,
    pub easing: Easing,
    pub active_sequence: Option<SequenceId>,
    playing: Option<(Instant, u32)>,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            time_ms: 0,
            channel: Channel::Property(Property::X),
            easing: Easing::Linear,
            active_sequence: None,
            playing: None,
        }
    }
}

impl Timeline {
    pub fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    pub fn seek(&mut self, time_ms: u32, duration: u32) {
        self.playing = None;
        self.time_ms = time_ms.min(duration);
    }

    pub fn pause(&mut self) {
        self.playing = None;
    }

    pub fn toggle_play(&mut self, now: Instant, duration: u32) {
        if self.playing.take().is_none() {
            if self.time_ms >= duration {
                self.time_ms = 0;
            }
            self.playing = Some((now, self.time_ms));
        }
    }

    pub fn tick(&mut self, now: Instant, duration: u32) {
        if let Some((start, offset)) = self.playing {
            self.time_ms = playback_time(offset, now.duration_since(start).as_millis(), duration);
        } else {
            self.time_ms = self.time_ms.min(duration);
        }
    }
}

fn playback_time(offset: u32, elapsed_ms: u128, duration: u32) -> u32 {
    ((u128::from(offset) + elapsed_ms) % u128::from(duration.max(1))) as u32
}

pub(crate) fn value(node: &Node, property: Property) -> f64 {
    match property {
        Property::X => node.bounds.x,
        Property::Y => node.bounds.y,
        Property::Width => node.bounds.width,
        Property::Height => node.bounds.height,
        Property::Opacity => node.opacity,
        Property::Rotation => node.rotation,
        Property::Radius => node.kind.corner_radius().unwrap_or(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn playback_uses_elapsed_time_loops_and_pauses() {
        let start = Instant::now();
        let mut timeline = Timeline::default();
        timeline.seek(500, 2000);
        timeline.toggle_play(start, 2000);
        timeline.tick(start + Duration::from_millis(2250), 2000);
        assert_eq!(timeline.time_ms, 750);
        timeline.pause();
        timeline.tick(start + Duration::from_secs(10), 2000);
        assert_eq!(timeline.time_ms, 750);
    }

    #[test]
    fn seeking_stops_playback_and_end_restarts_from_zero() {
        let start = Instant::now();
        let mut timeline = Timeline::default();
        timeline.toggle_play(start, 2000);
        timeline.seek(5000, 2000);
        assert!(!timeline.is_playing());
        assert_eq!(timeline.time_ms, 2000);
        timeline.toggle_play(start, 2000);
        assert_eq!(timeline.time_ms, 0);
        timeline.tick(start + Duration::from_millis(100), 2000);
        assert_eq!(timeline.time_ms, 100);
    }
}
