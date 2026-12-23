//! Hardware benchmark through the application's own canvas path.
//!
//! `designer --benchmark 5000` opens the normal window on a generated scene
//! (see [`designer_core::benchmark`]) and pans the canvas a little on every
//! frame, so each frame runs the real path: the shell renders, the canvas
//! host builds the Vello scene, renders it into a shared texture and GPUI
//! composites it with the rest of the interface. After the requested frames
//! it writes a JSON report and quits.
//!
//! The report gives distributions (mean, p50, p95, p99, max), never a single
//! frames-per-second figure. GPU execution time is not measured separately:
//! the frame interval is what a user sees, the canvas work is what the
//! interface thread spends on the canvas.

use std::time::{Duration, Instant};

use designer_core::{Color, Operation, benchmark::Scene};

/// Frames discarded at the start: shader compilation and first layouts.
pub const WARMUP_FRAMES: usize = 60;
/// Transactions timed for each instance synchronization figure.
pub const SYNC_ROUNDS: usize = 40;
/// How far the view swings left and right, in physical pixels.
const PAN_AMPLITUDE: f64 = 48.0;
/// Phase advance per frame of the pan swing, in radians.
const PAN_STEP: f64 = 0.05;

/// Summary of a set of durations, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distribution {
    /// Number of samples.
    pub samples: usize,
    /// Arithmetic mean.
    pub mean: f64,
    /// Median.
    pub p50: f64,
    /// 95th percentile (nearest rank).
    pub p95: f64,
    /// 99th percentile (nearest rank).
    pub p99: f64,
    /// Largest sample.
    pub max: f64,
}

impl Distribution {
    /// Summarize samples; `None` when there are none.
    pub fn of(samples: &[Duration]) -> Option<Self> {
        if samples.is_empty() {
            return None;
        }
        let mut ms: Vec<f64> = samples.iter().map(|d| d.as_secs_f64() * 1e3).collect();
        ms.sort_by(f64::total_cmp);
        let rank = |fraction: f64| {
            let index = (fraction * ms.len() as f64).ceil() as usize;
            ms[index.clamp(1, ms.len()) - 1]
        };
        Some(Self {
            samples: ms.len(),
            mean: ms.iter().sum::<f64>() / ms.len() as f64,
            p50: rank(0.50),
            p95: rank(0.95),
            p99: rank(0.99),
            max: ms[ms.len() - 1],
        })
    }

    fn json(&self) -> serde_json::Value {
        let round = |value: f64| (value * 1000.0).round() / 1000.0;
        serde_json::json!({
            "samples": self.samples,
            "mean_ms": round(self.mean),
            "p50_ms": round(self.p50),
            "p95_ms": round(self.p95),
            "p99_ms": round(self.p99),
            "max_ms": round(self.max),
        })
    }
}

/// Time of one transaction that edits a layer, alternating two fills so
/// every round really changes the document.
fn time_edits(scene: &Scene, layer: designer_core::NodeId, rounds: usize) -> Vec<Duration> {
    let fills = [Color::rgb(105, 87, 235), Color::rgb(92, 200, 165)];
    (0..rounds)
        .map(|round| {
            let began = Instant::now();
            let result = scene.document.transact(&[Operation::SetFill {
                page: scene.page,
                node: layer,
                fill: Some(fills[round % 2]),
            }]);
            let elapsed = began.elapsed();
            debug_assert!(result.is_ok());
            elapsed
        })
        .collect()
}

/// Transaction cost on the scene: editing an ordinary layer, and editing a
/// layer of the main component, which every instance then follows.
#[derive(Clone, Copy, Debug)]
pub struct SyncCost {
    /// Edit that reaches no instance.
    pub plain: Option<Distribution>,
    /// Edit that reaches every instance.
    pub main: Option<Distribution>,
}

/// Measure [`SyncCost`] with [`SYNC_ROUNDS`] transactions each.
pub fn sync_cost(scene: &Scene) -> SyncCost {
    SyncCost {
        plain: Distribution::of(&time_edits(scene, scene.plain_layer, SYNC_ROUNDS)),
        main: Distribution::of(&time_edits(scene, scene.main_layer, SYNC_ROUNDS)),
    }
}

/// Frame measurements taken by the canvas host while the benchmark runs.
#[derive(Debug)]
pub struct Recorder {
    target: usize,
    started: Instant,
    last_paint: Option<Instant>,
    intervals: Vec<Duration>,
    work: Vec<Duration>,
    compositor_waits: u32,
    accessibility: Vec<Duration>,
    shell_build: Vec<Duration>,
    phase: f64,
    size: (u32, u32),
}

impl Recorder {
    /// Measure `frames` frame intervals after [`WARMUP_FRAMES`] paints.
    pub fn new(frames: u32) -> Self {
        // One paint more than intervals: an interval needs two paints.
        let target = WARMUP_FRAMES + frames as usize + 1;
        Self {
            target,
            started: Instant::now(),
            last_paint: None,
            intervals: Vec::with_capacity(target),
            work: Vec::with_capacity(target),
            compositor_waits: 0,
            accessibility: Vec::with_capacity(target),
            shell_build: Vec::with_capacity(target),
            phase: 0.0,
            size: (0, 0),
        }
    }

    /// Horizontal view offset for the next frame, relative to the fitted
    /// view, in physical pixels.
    pub fn next_offset(&mut self) -> f64 {
        self.phase += PAN_STEP;
        PAN_AMPLITUDE * self.phase.sin()
    }

    /// Record one canvas paint: when it began, how long the canvas work took,
    /// whether it had to wait for the compositor, and the target size.
    pub fn record(&mut self, began: Instant, work: Duration, waited: bool, size: (u32, u32)) {
        if self.finished() {
            return;
        }
        if let Some(previous) = self.last_paint.replace(began) {
            self.intervals.push(began - previous);
        }
        self.work.push(work);
        if waited {
            self.compositor_waits += 1;
        }
        self.size = size;
    }

    /// Record the interface work of one shell render: building the
    /// accessibility tree and building the element tree of the screen.
    pub fn record_ui(&mut self, accessibility: Duration, shell_build: Duration) {
        if self.finished() {
            return;
        }
        self.accessibility.push(accessibility);
        self.shell_build.push(shell_build);
    }

    /// Whether every requested frame was recorded.
    pub fn finished(&self) -> bool {
        self.work.len() >= self.target
    }

    /// Measured frame intervals, after the warm-up.
    fn measured_intervals(&self) -> &[Duration] {
        &self.intervals[WARMUP_FRAMES.min(self.intervals.len())..]
    }

    /// Intervals longer than `limit`.
    fn longer_than(&self, limit: Duration) -> usize {
        self.measured_intervals()
            .iter()
            .filter(|interval| **interval > limit)
            .count()
    }
}

/// Everything the report states about the machine and the scene.
pub struct Context<'a> {
    /// The scene that was rendered.
    pub scene: &'a Scene,
    /// Transaction cost measured before the window opened.
    pub sync: SyncCost,
    /// Zoom in percent; without one the whole scene is seen.
    pub zoom: Option<f64>,
    /// GPU adapter name.
    pub adapter: &'a str,
    /// Driver name and version as wgpu reports them.
    pub driver: &'a str,
    /// Interface scale factor.
    pub scale: f32,
}

/// The JSON report of a finished run.
pub fn report(recorder: &Recorder, context: &Context<'_>) -> serde_json::Value {
    let intervals = recorder.measured_intervals();
    let interval = Distribution::of(intervals);
    let skip =
        |samples: &[Duration]| Distribution::of(&samples[(WARMUP_FRAMES + 1).min(samples.len())..]);
    let work = skip(&recorder.work);
    // Without a refresh-rate query, a frame counts as late when it took more
    // than one and a half times the median interval.
    let late = interval.map_or(0, |d| {
        recorder.longer_than(Duration::from_secs_f64(d.p50 * 1.5 / 1e3))
    });
    let json = |d: Option<Distribution>| d.map_or(serde_json::Value::Null, |d| d.json());
    serde_json::json!({
        "benchmark": "designer canvas pan",
        "version": env!("CARGO_PKG_VERSION"),
        "build": if cfg!(debug_assertions) { "debug" } else { "release" },
        "layers": context.scene.layers,
        "instances": context.scene.instances,
        "zoom_percent": context.zoom,
        "adapter": context.adapter,
        "driver": context.driver,
        "canvas_px": [recorder.size.0, recorder.size.1],
        "scale": context.scale,
        "warmup_frames": WARMUP_FRAMES,
        "frames": intervals.len(),
        "duration_s": (recorder.started.elapsed().as_secs_f64() * 100.0).round() / 100.0,
        "frame_interval": json(interval),
        "canvas_work": json(work),
        "accessibility_tree": json(skip(&recorder.accessibility)),
        "shell_build": json(skip(&recorder.shell_build)),
        "late_frames": late,
        "late_rule": "interval above 1.5 times the median interval",
        "intervals_over_16_7ms": recorder.longer_than(Duration::from_micros(16_667)),
        "intervals_over_33_3ms": recorder.longer_than(Duration::from_micros(33_333)),
        "compositor_waits": recorder.compositor_waits,
        "transaction_plain_layer": json(context.sync.plain),
        "transaction_main_layer": json(context.sync.main),
        "notes": [
            "frame_interval is the time between canvas paints; canvas_work is interface-thread time spent building and submitting the canvas frame",
            "accessibility_tree and shell_build are interface-thread time per shell render; GPUI layout and painting of the interface are not broken out",
            "GPU execution time is not measured separately",
            "transaction_* time one document transaction, including instance synchronization, layout and validation",
        ],
    })
}

/// A one-paragraph summary for the console.
pub fn summary(report: &serde_json::Value) -> String {
    let get = |key: &str, field: &str| {
        report[key][field]
            .as_f64()
            .map_or_else(|| "n/a".to_owned(), |v| format!("{v:.2}"))
    };
    format!(
        "{} layers on {} ({}), {} frames: interval mean {} ms, p95 {} ms, p99 {} ms, max {} ms; \
         canvas work p95 {} ms; shell build p95 {} ms; accessibility p95 {} ms; late frames {}; \
         edit main p95 {} ms, plain p95 {} ms",
        report["layers"],
        report["adapter"].as_str().unwrap_or("?"),
        report["build"].as_str().unwrap_or("?"),
        report["frames"],
        get("frame_interval", "mean_ms"),
        get("frame_interval", "p95_ms"),
        get("frame_interval", "p99_ms"),
        get("frame_interval", "max_ms"),
        get("canvas_work", "p95_ms"),
        get("shell_build", "p95_ms"),
        get("accessibility_tree", "p95_ms"),
        report["late_frames"],
        get("transaction_main_layer", "p95_ms"),
        get("transaction_plain_layer", "p95_ms"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(values: &[u64]) -> Vec<Duration> {
        values.iter().map(|v| Duration::from_millis(*v)).collect()
    }

    #[test]
    fn distributions_use_nearest_rank_percentiles() {
        let d = Distribution::of(&ms(&(1..=100).collect::<Vec<_>>())).expect("samples");
        assert_eq!(d.samples, 100);
        assert!((d.mean - 50.5).abs() < 1e-9);
        assert_eq!((d.p50, d.p95, d.p99, d.max), (50.0, 95.0, 99.0, 100.0));
        let one = Distribution::of(&ms(&[7])).expect("one sample");
        assert_eq!((one.p50, one.p99, one.max), (7.0, 7.0, 7.0));
        assert!(Distribution::of(&[]).is_none());
    }

    #[test]
    fn the_recorder_skips_the_warm_up_and_counts_late_frames() {
        let mut recorder = Recorder::new(10);
        let start = Instant::now();
        let mut at = start;
        for frame in 0..WARMUP_FRAMES + 20 {
            // One slow frame after the warm-up.
            let step = if frame == WARMUP_FRAMES + 3 { 50 } else { 10 };
            at += Duration::from_millis(step);
            recorder.record(at, Duration::from_millis(2), frame == 0, (800, 600));
        }
        assert!(recorder.finished());
        assert_eq!(recorder.work.len(), WARMUP_FRAMES + 11);
        let scene = designer_core::benchmark::scene(100).expect("a scene");
        let context = Context {
            scene: &scene,
            sync: sync_cost(&scene),
            zoom: None,
            adapter: "Test GPU",
            driver: "1.0",
            scale: 1.0,
        };
        let report = report(&recorder, &context);
        assert_eq!(report["frames"], 10);
        assert_eq!(report["canvas_work"]["samples"], 10);
        assert_eq!(report["late_frames"], 1);
        assert_eq!(report["compositor_waits"], 1);
        assert_eq!(report["frame_interval"]["p50_ms"], 10.0);
        assert_eq!(report["layers"], 100);
        assert!(report["transaction_main_layer"]["p95_ms"].is_number());
        assert!(summary(&report).contains("100 layers on Test GPU"));
    }

    #[test]
    fn the_pan_swings_both_ways_within_its_amplitude() {
        let mut recorder = Recorder::new(1);
        let offsets: Vec<f64> = (0..200).map(|_| recorder.next_offset()).collect();
        assert!(offsets.iter().all(|o| o.abs() <= PAN_AMPLITUDE));
        assert!(offsets.iter().any(|o| *o > 40.0) && offsets.iter().any(|o| *o < -40.0));
    }
}
