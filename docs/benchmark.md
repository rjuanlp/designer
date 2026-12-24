# Hardware benchmark

## What it measures

```powershell
cargo build --release --locked -p designer
$env:DESIGNER_DATA_DIR = "$env:TEMP\designer-benchmark"
target\release\designer.exe --size 1440x900 --benchmark 1000 --frames 600 --report bench-1000.json
```

The application opens its normal window on a generated scene and pans the
canvas a little on every frame, so every frame takes the real path: the shell
renders, the canvas host builds the Vello scene, renders it into a texture
and the interface engine composites it with the interface. The first 60 frames are
discarded (shader compilation, first layouts). It then writes a JSON report
and quits. The release build has no console: read the report file. Use a new
`DESIGNER_DATA_DIR` so preferences and recovery files of normal use are not
involved.

The scene (`designer_core::benchmark`) is a grid of cards of five layers
each: a stroked, clipping frame, a rounded rectangle, an ellipse, a stroked
rectangle and a line of text. One card in ten is an instance of a main
component. `--benchmark` accepts 5 to 50,000 layers.

Without `--zoom` the whole scene is in view. `--zoom PERCENT` (0.1 to 25600) pans
around its middle at that zoom instead, which is how a large page is worked on.

Report fields, all distributions in milliseconds (mean, p50, p95, p99, max):

| Field | Meaning |
| --- | --- |
| `frame_interval` | Time between consecutive canvas paints: what the user sees. |
| `canvas_work` | Interface-thread time spent building and submitting the canvas frame. |
| `shell_build` | Interface-thread time building the element tree of the screen. |
| `accessibility_tree` | Interface-thread time building and comparing the accessibility tree. |
| `late_frames` | Intervals above 1.5 × the median interval. |
| `intervals_over_16_7ms`, `intervals_over_33_3ms` | Intervals longer than one 60 Hz or 30 Hz period. |
| `compositor_waits` | Frames drawn while a picture was still being read. |
| `transaction_plain_layer`, `transaction_main_layer` | One document transaction editing an ordinary layer, or a layer of the main component that every instance follows; both include instance synchronization, layout and validation. |

Not measured separately: GPU execution time, and layout and painting of
the interface (they are inside `frame_interval`). The display refresh rate is
not queried. Results depend on power settings: a laptop on battery or in a
power-saving mode gives different figures. Report the adapter, driver,
canvas size and power state with any result, never a single FPS number.

## Results

### Current: after the interface fixes

Release build, 2026-12-21, with the virtualized layers panel and the cached
accessibility tree. Same machine and canvas as below; the median interval of
about 7 ms shows the display ran at 144 Hz during these runs (refresh rate is
not queried; see the note on the first runs). Reports:
`replica/benchmarks/2026-12-21-rtx4050-ui-fix-*.json`.

| Layers (instances) | Frames | Interval mean / p95 / p99 / max | Canvas work p95 | Shell build p95 | Accessibility p95 | Intervals over 16.7 / 33.3 ms | Transaction p95, main / plain |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 100 (2) | 600 | 7.0 / 8.5 / 9.1 / 10.5 | 2.0 | 0.15 | 0.01 | 0 / 0 | 0.11 / 0.07 |
| 1,000 (20) | 600 | 6.9 / 7.9 / 8.3 / 8.8 | 2.6 | 0.30 | 0.01 | 0 / 0 | 0.79 / 0.84 |
| 5,000 (100) | 600 | 19.0 / 24.5 / 26.8 / 31.5 | 19.6 | 1.1 | 0.01 | 391 / 0 | 5.7 / 5.5 |
| 10,000 (200) | 600 | 33.8 / 48.3 / 61.2 / 69.7 | 36.1 | 2.3 | 0.01 | 600 / 101 | 14.8 / 12.1 |

Reading:

- Up to 1,000 layers panning keeps up with a 144 Hz display.
- From 5,000 layers the canvas work (building and encoding the Vello scene
  on the interface thread) sets the pace; the interface itself stays near
  1–2 ms. A second run at 5,000 layers gave a 16.4 ms mean, so expect a few
  milliseconds of run-to-run variation.
- The accessibility tree is now rebuilt only when what it describes
  changes, so panning costs about 10 µs there.

### First run: before the interface fixes

Release build, 2026-12-21, commit after `c366fb9` on `codex/layout-components`.
NVIDIA GeForce RTX 4050 Laptop GPU, driver 32.0.16.2147, Direct3D 12, canvas
928 × 751 physical pixels at scale 1.0, power state not controlled. Reports:
`replica/benchmarks/2026-12-21-rtx4050-*.json`.

| Layers (instances) | Frames | Interval mean / p95 / p99 / max | Canvas work p95 | Shell build p95 | Accessibility p95 | Transaction p95, main / plain |
| --- | --- | --- | --- | --- | --- | --- |
| 100 (2) | 600 | 16.7 / 19.7 / 21.8 / 30.7 | 2.4 | 1.0 | 0.6 | 0.19 / 0.14 |
| 1,000 (20) | 600 | 115.7 / 146.1 / 177.0 / 212.6 | 5.9 | 9.2 | 11.4 | 1.49 / 1.58 |
| 5,000 (100) | 120 | 783.6 / 992.2 / 1065.1 / 1544.5 | 32.6 | 43.5 | 263.1 | 10.2 / 9.3 |

Reading:

- At 100 layers panning follows the display (median 16.7 ms: the display
  ran at 60 Hz during these runs, against 144 Hz in the current ones); 2 of 600
  intervals were late.
- At 1,000 and 5,000 layers the interface, not the canvas, sets the pace.
  The measured pieces add up to about 20 ms (1,000) and 270 ms (5,000) per
  frame; the rest of the interval is GPUI, used then, laying out and painting the
  interface, where the layers panel builds a row for every layer, visible or
  not. The accessibility tree is rebuilt for every layer on every render and
  dominates at 5,000 layers.
- The canvas path grows with the scene (2.4 → 5.9 → 32.6 ms p95); at 5,000
  layers it alone exceeds a 60 Hz frame.
- Instance synchronization is not the bottleneck: an edit that reaches every
  instance costs about the same as one that reaches none. Every transaction
  grows with document size (about 10 ms at 5,000 layers) because it copies,
  synchronizes, lays out and validates the whole document.
- A first run on the same machine gave a 74 ms mean interval at 1,000 layers
  against 116 ms in the recorded run, so differences of that order between
  runs are noise from the machine state, not changes in the code.

## Known causes to address

Done: the layers panel builds only the visible rows; the accessibility tree
is rebuilt only when its inputs change, and raise/lower availability is
computed for the selected layer only (it was computed for every layer,
walking the tree each time). Still open:

1. Accessibility tree: when it is rebuilt it still describes every layer;
   describe only what is on screen.
2. Canvas: cache the Vello encoding of unchanged layers and text layouts
   between frames when only the view moves.
3. Transactions: avoid whole-document copies and full re-synchronization for
   edits that touch one subtree.
