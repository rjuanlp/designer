# Roadmap

1. Reproducible Rust/MSVC build and GPUI–Vello graphics feasibility. Works on
   one machine; DPI change, device loss and hybrid-GPU checks remain open.
2. **Active:** native shell (read-only structure done) and the
   create/draw/animate/save/reopen/MCP/undo vertical slice.
3. Vector tools, typography, layout, components and local styles.
4. Advanced animation, nested sequences and morphing.
5. Interactive states, structured Figma migration, accessibility and complete
   MCP capability coverage.
6. Hardware benchmark, packaging, fork onboarding and release review.

These are milestones, not completed capabilities or promised dates. See
[features](replica/features.csv) for current status. No cloud, developer mode,
code generation, animation export or binary .fig compatibility is planned.

Implementation checkpoint **hito 3** (separate from roadmap item 3): basic
create/draw/save/reopen/undo is implemented. Text, animation UI and MCP in the
full vertical slice remain pending. See the build log for validation.

Implementation checkpoint **hito 4**: keyframe editing, playback, preset
easing curves and nested sequences are implemented. Core path rendering and
same-topology morph evaluation are also implemented, and the core exposes an
atomic `SetPath` operation that preserves topology when morph keys exist.
Canvas path editing, morph-key authoring and direct curve editing remain
pending in the UI. Hito 4 and roadmap item 4 therefore remain partial;
interactive states are tracked in roadmap item 5. See the build log for
validation.

Implementation checkpoint **hito 5** on `codex/hito-5-finish` adds Windows
live GUI/MCP sharing, OS sidecar locks, capability discovery and AccessKit
semantics for every screen. Automated contracts cover session locking, the
real MCP binary over a test pipe, prototype transactions and accessibility
tree integrity. The running app was checked with a UI Automation client and the
real MCP binary (see the build log). Roadmap item 5 stays partial: screen-reader
speech (Narrator/NVDA), per-control accessibility rectangles, arrow-key list
navigation, non-Windows live transport and MCP coverage of model areas that do
not exist yet (components, styles, assets, layout) remain open.

Package 2 section A adds centered strokes and stroke hit-testing, rectangle/ellipse
conversion to paths with snapshot undo, custom cubic-bezier easing, schema v5
with v1–v4 loading, and solid Figma stroke import. Core, render, engine and MCP
contracts cover these features. Sections B and C add the GUI: pen tool, on-canvas
anchor and handle editing, stroke controls in the inspector, a Shape channel for
morph keys in the timeline (editable on the canvas at the playhead while
previewing) and a draggable cubic-bezier plot with numeric fields. These were
exercised in the running app with simulated input; a check with real input and
the inspector tooltip problem remain open, so the related items stay partial.

Package 3 (branch `codex/text-and-images`, implemented, awaiting the user's
real-input check): text styles and rendering with system fonts, PNG/JPEG image
assets inside `.dsg` (schema v6), text tool and image insertion. Section D,
requested by the user, adds an online font catalog (Google Fonts) whose families are
downloaded on demand, cached per user and embedded in the `.dsg` when used,
so files render the same on machines without those fonts. It uses network
access only when the user browses or picks a catalog font; the rest
of the app stays offline. Section C also adds drag-to-adjust on the
inspector's numeric fields (drag right to increase, left to decrease).

After package 5 and before the release review, a visual polish pass over the
whole interface (depth, hierarchy, interaction states, spacing) was requested
by the user: the current UI looks too flat.

Package 4 (branch `codex/layout-components`, implemented and exercised in
the running app with simulated input, awaiting the user's real-input check): auto layout and resize constraints (schema 7); main
components, variant sets and instances rebuilt in every transaction with
automatic overrides, detach, reset and variant swaps; local color and text
styles linked from layers; the Components screen (S03) with components,
styles, missing dependencies and overrides; Figma import of all of the
above; MCP capabilities cover the new operations.

Package 5 (**hito 6**, roadmap item 6, same branch): a hardware benchmark
through the real canvas path (`designer --benchmark N`,
[results](docs/benchmark.md)), `scripts/package.ps1` with license inventory
and checksums (written, not yet run), a fork guide built on the identity
module and a [release review](replica/release-review.md). On an RTX 4050 Laptop,
after virtualizing the layers panel and caching the accessibility tree,
panning keeps a 7 ms mean frame interval up to 1,000 layers and 19 ms at
5,000 (canvas-bound). Roadmap item 6 stays partial until the review's open
checks pass and other hardware is measured.
