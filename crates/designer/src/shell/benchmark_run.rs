//! Runs the hardware benchmark in the shell: a generated scene, one pan per
//! frame, then the report and quit.
use super::*;
use crate::benchmark;

/// A benchmark requested on the command line.
pub(super) struct BenchmarkRun {
    scene: designer_core::benchmark::Scene,
    sync: benchmark::SyncCost,
    zoom: Option<f64>,
    report: std::path::PathBuf,
    done: bool,
}

impl BenchmarkRun {
    /// Build the scene and time its transactions before the window shows it.
    pub(super) fn new(options: &crate::BenchmarkOptions) -> Result<Self, String> {
        let scene =
            designer_core::benchmark::scene(options.layers).map_err(|error| error.to_string())?;
        let sync = benchmark::sync_cost(&scene);
        Ok(Self {
            scene,
            sync,
            zoom: options.zoom,
            report: options.report.clone(),
            done: false,
        })
    }

    /// The document to open.
    pub(super) fn document(&self) -> Document {
        self.scene.document.clone()
    }
}

impl Shell {
    /// Keep frames coming while the benchmark runs; once it has every frame,
    /// write the report and quit.
    pub(super) fn benchmark_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(run) = self.benchmark.as_mut().filter(|run| !run.done) else {
            return;
        };
        let canvas = self.canvas.borrow();
        let Some(recorder) = canvas.benchmark() else {
            return;
        };
        if !recorder.finished() {
            drop(canvas);
            window.request_animation_frame();
            return;
        }
        let report = benchmark::report(
            recorder,
            &benchmark::Context {
                scene: &run.scene,
                sync: run.sync,
                zoom: run.zoom,
                adapter: canvas.adapter().unwrap_or("unknown"),
                driver: canvas.driver().unwrap_or("unknown"),
                scale: window.scale_factor(),
            },
        );
        drop(canvas);
        run.done = true;
        println!("{}", benchmark::summary(&report));
        let text = serde_json::to_string_pretty(&report).unwrap_or_default();
        match std::fs::write(&run.report, text) {
            Ok(()) => println!("Report written to {}", run.report.display()),
            Err(error) => eprintln!(
                "The benchmark report could not be written to {}: {error}",
                run.report.display()
            ),
        }
        cx.quit();
    }
}
