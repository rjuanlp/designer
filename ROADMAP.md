# Roadmap

| # | Milestone | State |
| --- | --- | --- |
| 1 | Reproducible Windows build and Vello graphics | Works on one machine. DPI change and device loss were provoked by test builds; other computers and hybrid GPUs are open. |
| 2 | Shell and the create, draw, animate, save, reopen, MCP and undo slice | Done. |
| 3 | Vector tools, typography, layout, components and local styles | Implemented; being tested by users. |
| 4 | Advanced animation, nested sequences and morphing | Implemented; being tested by users. |
| 5 | Interactive states, Figma migration, accessibility and MCP coverage | Partial: screen-reader speech, chaining states in the interface and non-Windows live MCP are open. |
| 6 | Benchmark, packaging, fork onboarding and release review | Partial: see the [release review](replica/release-review.md). |

Next, in no fixed order and without promised dates:
animated effects, drag reordering in auto layout, interactions from any state, tests on other GPUs, and a frozen
`.dsg` format. No cloud, developer mode, code generation or
writing of .fig files is planned. [Features](replica/features.csv) has the
status in detail.

## What makes it an alpha

Agreed with the project owner on 2026-12-22. Until then releases are previews.
An alpha is for real work: someone else can make a design from start to finish,
take it out of the program and not lose it. Only the first has been started.

1. Export to PNG, and to SVG if possible: made, also to PDF, and checked by its authors in one
   computer; nobody else has used it yet.
2. ~~Shadows and rotation, also when importing from Figma.~~ Done on 2026-12-23.
3. ~~A promise that files saved in the alpha open in every later version, with
   real files of each version kept as tests.~~ Done on 2026-12-23: one of each of the
   twelve versions, in `crates/designer-engine/tests/files`.
4. The owner makes a whole screen from start to finish, exports it and opens it again,
   with no unexpected exits and no lost work, writing down each place where the work
   gets stuck.

They are done in that order, and then comes `0.1.0-alpha.1`. On 2026-12-23 the owner
took out trying it on other computers, because it is hard to find who does it: the
alpha says that it has only been tried on one, with one graphics card. The same day the
owner took out the test with three to five designers, also hard to arrange, and takes
their own experience as that of an average user; the alpha says that too. Other computers, blur, masks,
several fills, combining shapes and signing the executable can
wait for the beta, which has everything planned and only gets fixes.

## Long-term goals

Wanted by the project owner; not scheduled.

- **Our own interface layer in place of GPUI.** Done:
  `crates/designer-ui` ([how](docs/build.md#interface-engine)). GPUI, its patch and
  the texture bridge were removed on 2026-12-23. Not tried: a screen reader, input
  methods with lists of candidates, two screens with different scales and other
  computers.
- **A prototype as one HTML file**, at the size it was designed, to send to someone.
  Not to publish web sites.
- **Faster start**, for example by keeping compiled GPU shaders on disk.

### Panels and tree before the alpha, and ideas for after it

Agreed with the owner on 2026-12-23, without dates. Panels and the
tree are built first, in this order, and then what is left of the alpha. The rest
follows after it, in the order of the list.
[How to build them](replica/design/panels.md): look at the drawing, play it and try the
app before each step.

1. Search and filters in the tree, which need nothing else. **Done.**
2. Color marks of layers, which change the `.dsg` format. **Done.**
3. One base for every panel: its tab, its size and its place. **Done.**
4. At hand: move, join in tabs and resize. **Done.**
5. Save arrangements, one for each mode, and go back to the original. **Done.**
6. Clear: join floating panels to each other and fold them. **Done.**
7. Focus: the button of the tree, and the piece making room for the panels. **Done.**

- **Panels that each person arranges**: move them by their tab, join them in tabs,
  dock, float, resize and fold them, in the three arrangements (at hand, clear and
  focus), which can be saved and put back as they were. In focus a button opens the
  tree, which goes on to the next piece without leaving it. Drawn in
  `propuestas/paneles-y-arbol.dsg`.
- **A layers tree with search**, filters by kind and color marks, in the same drawing.
- **Blend modes** for layers and groups (multiply, screen, overlay and the other
  usual ones), kept when importing from Figma and exporting to SVG and PDF.
- **Ready-made animations** to apply to a layer, and saving your own.
- **Variables** for colors, spacing and sizes, with light and dark values.
- **Components shared between documents**, without a cloud.
- **Local version history** of a document.
- **Saved actions**: a series of steps repeated with one button.
- **A grid** to lay out layers, and **changes by resolution**: what a frame does from a
  given size on. An interface that people draw needs both to fit any window.
- **A brush** that leaves a filled vector, with few and well placed points, and brushes that
  can be edited; with the mouse at first.
- **A box of interactions** to use the same ones in several buttons.
- **An interface that each person builds, and plugins.** One piece of work, as both need a
  list of functions with stable names. Asked by the owner on 2026-12-24.
  - Designer provides the functions, and nobody can change what they do. How a bar looks
    and how it behaves belong to the person: which functions it has, their order, icons and
    shape, when it shows, where, and how it moves.
  - It is made on the canvas, with the tools of the design and of the prototypes, and moments
    of the program: a text is selected, a mode begins, something is dragged. Behavior is
    chosen as "when this, do that", with no free code. The same thing can be seen and edited
    as text, in a simple format, but nobody has to.
  - A shortcut always brings back the original interface, and what is too small or cannot be
    read is pointed out.
  - Plugins add functions to that list, isolated and with permissions, over the same
    operations as MCP. What they add can be put in any bar.
  - In order: a bar of one's own, plugins without a panel, whole panels drawn by the person,
    and plugins with panels.
- **Export to Lottie**, with a report of what is lost.

## History

The notes below were written as each part landed and describe that moment.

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

Package 3 (merged 2026-12-21): text styles and rendering with system fonts, PNG/JPEG image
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

Package 4 (merged 2026-12-21, exercised with simulated input): auto layout and resize constraints (schema 7); main
components, variant sets and instances rebuilt in every transaction with
automatic overrides, detach, reset and variant swaps; local color and text
styles linked from layers; the Components panel (S03) with components,
styles, missing dependencies and overrides; Figma import of all of the
above; MCP capabilities cover the new operations.

Package 5 (**hito 6**, roadmap item 6, merged 2026-12-21): a hardware benchmark
through the real canvas path (`designer --benchmark N`,
[results](docs/benchmark.md)), `scripts/package.ps1` with license inventory
and checksums, a fork guide built on the identity
module and a [release review](replica/release-review.md). On an RTX 4050 Laptop,
after virtualizing the layers panel and caching the accessibility tree,
panning keeps a 7 ms mean frame interval up to 1,000 layers and 19 ms at
5,000 (canvas-bound). Roadmap item 6 stays partial until the review's open
checks pass and other hardware is measured.
