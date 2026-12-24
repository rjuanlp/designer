# Build log

| Date | Surface | Status | Evidence / missing work |
| --- | --- | --- | --- |
| 2026-11-17 | S02/S04 package 2 (pen, paths, strokes, shape keys, curves) | partial | Branch `codex/paths-and-strokes`: `53b2809` (core strokes, ConvertToPath, cubic-bezier easing, `.dsg` v5), `ca657d0` (pen, path edit mode, stroke inspector), `fe9d6bc` (timeline Shape channel, easing plot, GUI fixes). Codex ran out of quota mid section C; Claude finished it. `scripts\verify.ps1` passed on `fe9d6bc`'s tree: 161 tests, 3 hardware-only ignored; fmt, clippy, doctests, rustdoc. Verified in the debug app with simulated input (1440x900 and maximized, dark theme): pen corners + drag smooth anchor with live handles and rubber band, Enter commits, click on the first anchor closes (highlight shown); new node selected with bounds covering handles; stroke recolor renders; double-click enters edit mode; anchor and handle drags recompute bounds; Ctrl+Z undoes a drag and stays in edit mode; Supr removes an anchor; Escape exits; ConvertToPath on the rounded "Botón principal" keeps the pill shape with editable anchors; Shape channel: keys at 0 and 1000 ms, canvas edit at the 1000 ms key, interpolated shape at 500 ms; easing plot: drag from the corner handle gives "Curva personalizada", x2 field accepts 0.3, Ctrl+Z restores Lineal. Found and fixed during the check: default stroke `#1E1E1E` invisible on the dark canvas (now `#8C8C8C`); path hint stayed after Escape; stroke width showed 2 without a stroke; shape keys could not be edited because preview mode blocked the canvas; easing handles on the plot edges could not be grabbed (half outside the hitbox), values showed six decimals; Codex had turned property and key buttons into identical icons (restored as text). Still open: no tooltip on any inspector button (pre-existing; layer, toolbar and timeline tooltips work); the timeline panel height makes the curve editor scroll; known blank first frame / `RefCell already borrowed`; real-input check by the user pending. |
| 2026-11-17 | S02 manual input check by the user | partial | The user tested on real hardware with the Latin American keyboard: Ctrl+wheel zoom about the pointer, Ctrl+= / Ctrl+- / Ctrl+0 / Ctrl+1, middle-button pan, Space+drag pan, dead-key accents and ñ in the inspector Name field, and the title-bar close button prompting for unsaved changes. All worked. The earlier failures were artifacts of simulated input. |
| 2026-11-17 | S02 timeline focus fix | partial | Closing the timeline now returns keyboard focus to the shell root, so shortcuts keep working when focus was on a timeline control. `scripts\verify.ps1` passed (143 tests, 3 hardware-only ignored; fmt, clippy, doctests, rustdoc). Verified in the app: click the 1000 ms mark, Ctrl+T closes the timeline, Ctrl+Mayús+L switches the theme with no extra click. |
| 2026-11-17 | S02/S04/S05 remaining package 1 GUI checks | partial | Same build as `7fc92a4`, 1440x900, light theme. Verified: prototype states list Down/End/Home after creating hover and click states for Avatar; per-state inspector override (opacity 40 on "Al pasar 1" dims the shape, "Inicial" keeps 100 and its own fill; reset icons shown); timeline sequence row Down/Up between Principal and Secuencia 1; keyframe row Down/End seeks to 1000 and 2000 ms; wheel pans the canvas; at 156 % a 120-unit capture drag moved Avatar X 24->126 with the shape staying under the pointer. Inconclusive with simulated input (need a manual check): Ctrl+wheel and Ctrl+= did not zoom (toolbar zoom works; Ctrl+T/Ctrl+S/Ctrl+Mayús+L do work, so the injected modifier or the LA layout `=` key is suspect); the LA acute dead key followed by `a` produced a plain `a`. Not testable with the tool: middle-button and Space+drag pan (no simultaneous hold and drag). Also seen: after closing the timeline with focus inside it, shortcuts needed a click on the canvas first; the first frame is blank until the window is activated. |
| 2026-11-17 | S01/S02/S07 package 1 GUI validation | partial | Review found arrow keys bound globally (stealing caret keys from inspector fields, sticky timeline routing) and the recovery orphan deleted before the new snapshot existed; Codex rescoped arrows to `VerticalList`/`TabList` contexts with per-item focus handles and fixed the order (`5613885`). Manual run then showed **every launch aborted**: the autosave loop used `tokio::time::sleep` inside GPUI's executor (no Tokio runtime); replaced with GPUI's timer. Verified on the real app (1440x900 and 390x844, light theme, `DESIGNER_DATA_DIR` scratch): Up/Down/End move layer selection and focus together; Home/Right/End inside the Name field move the caret without changing section or layer; edit -> snapshot `.dsg`+`.json`+`.lock` written; killed process -> restart shows "Hay una sesión recuperable" with Recuperar/Descartar/Dejar intacta; Recuperar restores the edit as unsaved and removes the old snapshot only after the new one exists; close with Descartar removes the snapshot and writes `preferences.json` (light, 1440x900); relaunch without flags applies them; Save As adds recents; Tab+Down+Enter opens a recent; Left wraps Documentos->Preferencias; Right moves Capas->Lienzo in narrow layout; Preferences shows pipe and `designer-mcp --connect/--open`. Captures: `S01-recovery-prompt.jpg`, `S07-preferences-agents-light.jpg`, `S02-paquete1-wide-light.jpg`, `S02-paquete1-narrow-light.jpg`. Not checked: prototype-state and timeline arrow lists, Ctrl+wheel, middle/Space pan, IME. Seen: a simulated click on the title-bar X did nothing while WM_CLOSE worked; the first frame stays blank until an input event (likely the known `RefCell already borrowed`); narrow zoom label shows "—". |
| 2026-11-17 | S04 path editing foundation | partial | Added atomic `SetPath` for existing path nodes; wrong node kinds are rejected, and document validation rejects invalid geometry or topology changes incompatible with existing morph keys. The operation is included in MCP capability discovery. `cargo test --locked -p designer-core` passed (27 tests). `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify.ps1` passed (142 tests; 3 hardware-only GPU tests ignored; fmt, clippy, doctests and rustdoc passed). Pen UI, conversion, strokes, morph-key UI and direct curve editing remain pending; no GUI validation was performed. |
| 2026-11-17 | S01/S02 package 1 follow-up | partial | Wired periodic dirty-session recovery snapshots with startup recover/discard/keep prompts, invalid-snapshot retention and save/replace/close cleanup; persisted theme/timeline/window size; added Up/Down/Home/End list navigation for layers, recent documents, prototype states and selected timeline sequence/keyframe rows, Left/Right section navigation, recent-document UI and live MCP pipe/command details in Preferences. `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify.ps1` passed: 141 tests passed, 3 hardware-only tests ignored; fmt, clippy, doctests and rustdoc passed. All these UI flows still need manual verification. |
| 2026-11-16 | S00 | partial | Workspace and deterministic Vello scene authored. Rust/MSVC installation started. GPU bridge, visual capture and 60 FPS benchmark remain unverified. |
| 2026-11-16 | S00 | partial | Rust 1.100.0/MSVC installed. Fixed `gpu_probe` for wgpu 30 (`apply_limit_buckets`); probe-only crates moved to dev-dependencies. `scripts/verify.ps1` passes locally (fmt, clippy, 5 tests, rustdoc). `gpu_probe` completed 120 offscreen frames on NVIDIA GeForce RTX 4050 Laptop GPU, DX12, driver 32.0.16.2124. `gpui_probe` window opens and responds. Bridge, integrated capture and 60 FPS benchmark still missing; CI not yet run. Known: future-incompat warning in transitive `proc-macro-error2` 2.0.1. |
| 2026-11-16 | S00 | partial | Added `designer-gpu-bridge` and vendored GPUI 0.2.2 with an external-texture patch. `composited_probe` shows Vello inside GPUI with clipping and an overlapping GPUI panel (`replica/clone-screens/S00.png`); 600 frames and a resize/minimize stress run completed with 0 skipped frames. Harder than expected: Direct3D 11 refuses the shared texture unless it also has the render-target flag. Missing: translucent canvas, popup occlusion, DPI change, device loss, hybrid-GPU adapter matching, release pacing, 60 FPS benchmark. |
| 2026-11-16 | S00 | partial | Translucent canvas and a GPUI deferred element verified by pixel sampling (`replica/clone-screens/S00-translucent.png`). Wrong assumption corrected: Vello writes straight alpha, so GPUI's stock sprite blend is the right one. Release build: 3,000 frames at a 6.96 ms mean interval, 0 skipped; 4 minute run with flat memory and handles but one undiagnosed 27.3 s painting gap (24 skipped frames, self-recovered). Shutdown errors traced to unpatched upstream GPUI. Missing: DPI change, device loss, hybrid-GPU adapter matching, real menus/tooltips, multi-hour run, 60 FPS benchmark. |
| 2026-11-16 | S02/S07 | partial | Application shell: `designer-core` (document tree, validation, sample), page display list and Vello scene in `designer-render`, and the `designer` GPUI app with tokens, Spanish strings, light/dark themes, wide/narrow layouts and keyboard focus. Canvas is rendered on demand through the bridge. Screenshots `S02-*.png`, `S03-pending-light.png`, `S07-preferences.png` at 1440 and 390 logical px. Read-only: no editing, persistence, text rendering, frame clipping, zoom or pan. Known: debug build shows an empty window for several seconds at start; long layer names are clipped without an ellipsis; a console window opens with the app; only 100% display scale was checked. |
| 2026-11-16 | Repository | partial | MIT license, English architecture/build/contribution/fork documentation and honest feature matrix established. |
| 2026-11-16 | S01/S02 hito 3 | done (basic editing checkpoint) | Continued Claude worktree after its quota stopped before GUI testing. Create/draw/move/delete and bounded undo/redo; validated DSG save/open with dirty-state prompts. Full verify script passed: 50 tests; 3 hardware-only tests skipped; fmt/clippy/doctests/rustdoc passed. GUI: new document, rectangle drag, undo/redo, save, overwrite, reopen and cancel-new with unsaved changes verified. Found and fixed a 28-unit drag error caused by status-row layout shifts; repeated 80x60 drag now changes bounds by exactly 80x60. Evidence: S02-hito3-wide.png. Text/pen, editable inspector, recovery, locks, animation UI and MCP remain outside this checkpoint; broad feature rows stay partial. Dependency future-compatibility warnings remain. |
| 2026-11-16 | S02 hito 3 narrow | verified | Reopened the saved file at 390x844 logical pixels; toolbar wraps and canvas tabs remain usable. Drew a 120x80 ellipse and undid it. Screenshot: S02-hito3-narrow.png. Wide flow tested at 1440x900. |
| 2026-11-16 | S04 hito 4 | partial | Added keyframe editing, playback, duration controls, preset easing curves, and nested sequences with local clocks and one-shot hold behavior. Core normalized paths now render and support same-topology morph keys in page or sequence timelines. Stability follow-up fixed morph-only playback detection, inherited/animated opacity and path hit testing; hardened geometry/interpolation and `.dsg` size handling; new writes use schema v2 while v1 remains readable. `scripts/verify.ps1` passes (hardware-only GPU tests skipped). Path editing/morph-key authoring UI and direct curve editing remain pending; UI has not been visually exercised. Interactive states are tracked in S05. |
| 2026-11-16 | S05 hito 5 | partial | Added persisted hover/click states, node overrides, transition evaluation and an interruptible preview with create/select/remove controls. Core tests cover evaluation, reversal, invalid targets, mismatched trees and `.dsg` round-trip. Captured 390/1440 px views (`S05-hito5-*.png`) and manually checked state creation/selection; UI edits only basic generated states rather than arbitrary override values. |
| 2026-11-16 | S06 hito 5 | partial | Added local structured Figma JSON import with bounded file/page/node counts, ID mapping, hierarchy preservation, solid fills and a loss report for unsupported geometry/styles/layout. Import tests cover nested bounds, truncation, invalid fills, warnings and limits. Captured empty import state at 390/1440 px (`S06-hito5-*.png`); report-filled UI not manually exercised. Binary `.fig`, assets and components remain unsupported. |
| 2026-11-16 | MCP hito 5 | partial | Added a headless `rmcp` stdio server with revision-checked atomic transactions, document read/create, undo/redo, save/import and evaluated still snapshots. Protocol tests exercise initialization, tool discovery/calls, stale-revision rejection and create-animate-save-reopen. At this earlier checkpoint live sharing and process coordination were pending; superseded by the completion-branch row below. |
| 2026-11-16 | Accessibility hito 5 | blocked/partial | Existing focus ring and Tab/Shift+Tab remain. This earlier assessment is superseded: the fork exposes AccessKit initialization/tree updates; the completion branch uses that API without further vendor changes. |
| 2026-11-16 | Hito 5 completion branch | automated | OS session locks; live MCP pipe override and capabilities; pure AccessKit builder and all-screen semantics. `scripts/verify.ps1` passes: 110 tests, 3 hardware-only tests ignored; fmt, clippy, doctests and rustdoc clean. |
| 2026-11-16 | Hito 5 review with a UI Automation client | partial | Debug build driven through `System.Windows.Automation` and the real `designer-mcp --connect`. Verified: all six screens expose named tabs/buttons/lists/text with correct enabled state; tab selection, layer selection and button invocation through UIA act on the app; inspector rows read as `label: value`; live MCP read/transaction/stale-revision conflict/`save_as` against the open window, with the new layer appearing in the GUI tree and persisting on reopen; a mutation is rejected while the unsaved-changes prompt is open and reads still succeed; headless `--open` of a file held by the GUI fails with the lock error and a stale sidecar left by a killed process does not block; a second window starts and reports that the live MCP connection is taken. Found and fixed in review: empty names on text nodes, unselected tabs/layers without a selection pattern, per-frame tree updates during playback, revision reset on document replacement. Not exercised: Narrator/NVDA speech output, rejection during a canvas drag, narrow layout, per-control bounds (not provided). |

## 2026-11-18 — Package 3 section A (branch `codex/text-and-images`)

Codex (`gpt-6-astra`, high) implemented text styles (`TextStyle`, line
height, alignment, sizing modes), `NodeKind::Image` with content-addressed
PNG/JPEG assets, `AddImageAsset`/`SetText`/`SetTextStyle`/
`SetImageScaleMode`, `.dsg` schema 6 with `assets/<sha256>.<ext>` entries
(hash, format and size verified on read; unused assets dropped on save),
recovery snapshots with images, the engine `TextMeasurer` hook applied on
every session commit (GUI and MCP), and Figma TEXT style import. Claude's
review sent back: legacy text without `style` and Figma text without
`textAutoResize` keep fixed bounds; both fixed. Claude ran
`scripts\verify.ps1`: exit 0, 168 tests passed, 3 GPU tests ignored. Text
and image rendering and UI are not done yet (sections B and C).

## 2026-11-18 — Package 3 section B (branch `codex/text-and-images`)

Codex (`gpt-6-astra`, high) implemented image rendering (cover/contain/
stretch, clipping, opacity, strokes, placeholder for undecodable data,
bounded decode cache) and most of text rendering with `parley = 0.13.0`
(shares `linebender_resource_handle`/`skrifa` with vello 0.12, one peniko).
Its sandbox had no network, so Claude added parley and ran `cargo fetch`.
Codex then ran out of quota while adding tests; Claude finished: fixed the
GPU test for wgpu 30 (`get_mapped_range` returns `Result`) and removed a
redundant measurer registration (`Session::succeeding` keeps it).
`scripts\verify.ps1 -Gpu`: exit 0, 180 tests passed, including
`text_and_image_render_to_pixels` on an RTX 4050 (Dx12). Running app
(`target\debug\designer.exe --size 1440x900`): the sample document's text
layers now render on the canvas with accents ("Lucía Ferrer",
"Diseñadora de producto"). The text tool, inspector and image insertion are
section C.

## 2026-11-18 — Package 3 section C, part 1 (branch `codex/text-and-images`)

Codex had no quota (resets ~4:45 AM), so Claude implemented: inspector text
fields (Fuente, Tamaño, Peso, Cursiva, Interlineado, Espaciado; text fill
labeled "Color"), icon groups for alignment, text box mode and image scale,
"Tamaño original", width/height edits that switch auto-width text to auto
height / fixed in the same transaction, image insertion (toolbar button,
Ctrl+Shift+K, drop files on the canvas; one transaction, 80% of the view,
inside a selected frame) and drag-to-adjust on numeric field labels (right
increases, left decreases; Shift ×10, Alt ×0.1; Esc cancels; one undo step)
plus Up/Down in focused numeric fields. `scripts\verify.ps1`: exit 0 (62
tests in the `designer` crate). Running app: dragging the "Tamaño" label
grew "Lucía Ferrer" live from 16 to 43 and committed once (bounds
re-measured to 219×57); one Ctrl+Z restored it; "Centrar" applied and the
auto-width box re-measured. Tooltips: the new alignment/box buttons show
them, but toggles inside the field rows (Visible, Cursiva, sin relleno)
still do not — root cause not found yet. Image insertion was not exercised
in the GUI yet.

## 2026-11-18 — Package 3 section C, part 2: text tool (branch `codex/text-and-images`)

Claude implemented (Codex out of quota) the text tool: click for auto-width
text, horizontal drag for wrapping text, inside the innermost frame under
the pointer, readable default ink (dark on light frames, light on the
canvas); double click or Enter on a text layer edits it with everything
selected. Typing shows a live preview drawn by the canvas renderer, caret
and selection come from the same Parley layout, input goes through GPUI's
platform input handler (dead keys/IME), Enter adds a line, Esc/Ctrl+Enter
or a click outside commits one transaction (new text left empty creates
nothing; an emptied text is deleted). `scripts\verify.ps1`: exit 0, 190
tests passed.

Running app (fresh `DESIGNER_DATA_DIR`, simulated input): created "Hola
señor" inside the profile frame (ink #1E1E1E), double-click + End + Enter
added "Línea dos" (height re-measured to 42.56), Ctrl+Z undid each edit
separately and Ctrl+Y redid; a click inside the edited text placed the
caret where an "X" was then typed; a drag made a 211-wide auto-height
paragraph that wrapped. Ctrl+Shift+K opened the file dialog and inserted a
320×200 PNG at natural size; Ajustar, Rellenar and Tamaño original behaved
as specified; Save As wrote schema 6 with
`assets/<sha256>.png` (hash equal to the source file); reopening the file
and a recovery snapshot both restored the image. Observations: in the first
app instance typing after a text-tool click showed nothing and the tool
then would not switch to Text; not reproducible in a fresh instance.
Once, after Save As, the title kept the unsaved bullet; not reproducible.
The dialog's confirm button now reads "Insertar".

## 2026-11-18 — Package 3 section D: online font catalog (branch `codex/text-and-images`)

User decision: use the public Google Fonts catalog without an API key.
Claude implemented (Codex out of quota): font files as document assets
(`AddFontAsset`, `fonts/<sha256>.ttf` in the archive, only families some
text uses are written, hash checked on read); `designer_engine::font_catalog`
reading `fonts.google.com/metadata/fonts` (cached 7 days, stale copy used
offline) and downloading TrueType files through the `css2` API from
`fonts.gstatic.com` only, into `<data dir>/fonts`; `ureq 3.5.2` with Windows
native TLS and the system root store. The renderer registers downloaded and
embedded fonts in every text context. The inspector's "Fuente" row gained an
icon button that opens a picker with "En este equipo" and "Google Fonts"
groups filtered while typing.

`scripts\verify.ps1`: exit 0, 195 tests (a first run hit a transient Windows
"file in use" error in two existing session tests; rerun passed). The
network test (`--ignored`) loaded the real catalog (>1000 families) and
downloaded Lobster. Running app: opened the picker on "Nombre", typed
"lobster", chose Lobster; the text rendered in Lobster, the box re-measured
(87.14×18.4) and the status said it was embedded. Saved `lobster.dsg`
(contains `fonts/dfdc…ec03.ttf`, 392 208 bytes). Reopened with a fresh
`DESIGNER_DATA_DIR` (no cache): first try rendered the fallback because
embedded fonts were only registered on redraw; fixed by registering them on
every render; second try rendered Lobster from the embedded file.

## 2026-11-18 — Package 4 section A: auto layout and constraints (branch `codex/layout-components`)

Claude implemented (Codex out of quota until ~4:45 AM). Core: `NodeLayout`
on every node (auto layout on frames: direction, gap, padding, align,
justify, hug; child fill/absolute; constraints), resolved at the end of
every transaction, constraints applied when `set_bounds` resizes a frame,
one `set_layout` operation, `.dsg` schema 7 (`docs/layout-format.md`).
Inspector: auto layout icon toggle and Shift+A, Dirección, Alinear,
Distribuir, Ancho/Alto (Fijo/Ajustar/Rellenar), Posición, constraint rows,
Espacio and Margen int. fields with drag-to-adjust. `scripts\verify.ps1`:
exit 0, 201 tests.

Running app (simulated input): on "Paleta" the auto layout button turned
the swatches into a hugging row (300×68, gap and padding 10); "Columna"
stacked them; dragging the "Espacio" label set gap 32 and the column
re-laid live (height 388); Shift+A removed auto layout keeping positions;
"Tinta" set to "Derecha" kept its right distance when Paleta's width went
from 68 to 268 while the other swatches stayed left. Known limits:
dragging a child inside an auto layout frame snaps back (no reordering by
drag yet); animated sizes do not re-run layout.

## 2026-12-16 — Package 4 section B: components (branch `codex/layout-components`)

Core (`561b89d`, before the user's new rule): component roles (main, set,
instance, copy), sync in every transaction, automatic overrides, protected
instance structure, detach, reset, variants and variant swaps; six contract
tests passed then (`crates/designer-core/tests/components.rs`), see
`docs/components-format.md`. Inspector (this commit): "Componente" rows
(Crear componente, Ctrl+Alt+K; Insertar instancia; Añadir variante;
instance: Ir al principal, Restablecer cambios, Separar instancia, variant
property buttons per axis; copies: Parte de una instancia), "Propiedades"
field for a main's variant values, five new icons.

Codex: `gpt-6-astra` is no longer offered to the ChatGPT account (catalog:
gpt-reserve, gpt-6-luna, gpt-5.6-terra, gpt-5.6-luna); Claude kept
implementing. The user asked not to generate executables unless asked, so
this commit was checked only with `cargo check`/`cargo clippy --workspace
--all-targets -D warnings` (clean); tests were not run and the app was not
built or exercised.

## 2026-12-16 — Package 4 section C: local styles and the Components screen

Core (`4e4fdc1`): color and text styles, layer links (fill, stroke, text)
applied in every transaction before components and layout, hand edits
unlink, deleting keeps values; 3 contract tests. UI (this commit):
inspector rows "Estilo relleno/trazo/texto" (link, unlink, create from the
current value) and the Components screen (S03): components with page and
instance count (show in Design, insert instance), color styles with
editable name and color and usage, text styles with editable name, "take
from selected text" and delete, missing dependencies (show, detach) and
instances with overrides (show, reset). `scripts\verify.ps1`: a first run
failed compiling tests with gpui items unresolved in unchanged files
(transient incremental-cache failure after clippy had passed); the rerun
exited 0. Not yet exercised in the running app (the access request to
designer.exe expired unanswered).

## 2026-12-16 — Package 4 section D: MCP coverage and Figma import

Figma structured import now maps auto layout (direction, item spacing,
padding, alignment, distribution, hug via sizing modes; children's
layoutGrow/layoutAlign/layoutSizing FILL and absolute positioning),
constraints, COMPONENT/COMPONENT_SET (variant properties from
"Prop=Value" names), INSTANCE (linked to its component; layers linked by
the `I<instance>;<layer>` id, differences recorded as overrides; a
component missing from the file leaves a frame and a warning) and local
fill/stroke/text styles (created from their first use and linked). MCP
capabilities list the new operations and no longer report components,
styles, auto layout or text rendering as unsupported. New contract test
`crates/designer-engine/tests/figma_components.rs` also edits the imported
main and checks the instance follows while keeping its text.
`scripts\verify.ps1`: exit 0.

## 2026-12-21 — Package 4: components and styles in the running app

With the user's permission, exercised in `target\debug\designer.exe`
(fresh `DESIGNER_DATA_DIR`, simulated input): "+" on Tarjeta's fill
created and linked "Color 1"; Ctrl+Alt+K made Paleta a main ("Principal",
Propiedades field, instance and variant buttons); "Insertar instancia"
placed and selected an instance ("Instancia de «Paleta»"); the main's Tinta
set to green reached the instance; the instance's Tinta set to red showed
"Parte de una instancia" with reset enabled and stayed red after the main
changed to blue; "Añadir variante" wrapped Paleta in a set
(Variante=1/2); the instance's "Variante" row switched it to 2 ("Instancia
de «Paleta 2»") keeping the red override by name; the Components screen
listed both variants with instance counts, Color 1 (editable, "1 capa") and
the instance with "1 cambio"; editing Color 1 to #FFE082 there turned
Tarjeta yellow, and one Ctrl+Z restored it.

Usability issues found: (1) a copy inside an instance still shows geometry
fields and constraint rows whose edits are refused; (2) a new variant can
land on top of an existing instance (the set grows to the right of the
main); (3) in the layers panel an instance is listed above its main with the
same name, which is easy to confuse.

## 2026-12-21 — Package 4: the three usability fixes

(1) Layers inside an instance (`e2fb68c`): in the running app, Trazado
inside the Paleta instance shows Name, X, Y, Ancho and Alto as read-only
text, no constraint rows, and "Parte de una instancia". (2) "Añadir
variante" now also moves right, in the same transaction, the siblings in
the set's row that the grown set would cover (`variant_clearance` in
`shell/component_view.rs`; skipped under an auto layout parent): with an
instance placed 40 right of Paleta, adding a variant left the instance 40
right of the new set; one "Deshacer" reverted both, one "Rehacer" applied
both. (3) The layers panel marks mains and sets with the component icon and
instances with a new hollow diamond (`Icon::Instance`, 12 px). New tests:
two for the clearance, one for the layer mark (73 in `designer`).
`scripts\verify.ps1`: exit 0. Once during the session an undo seemed to
apply twice (the instance disappeared too); repeating the sequence did not
reproduce it, so it is noted as unconfirmed.

## 2026-12-21 — Package 5 (hito 6): benchmark, packaging, forks, release review

Benchmark through the application's real canvas path:
`designer --benchmark N [--frames N] [--report F]` opens a generated scene
(`designer_core::benchmark`: five-layer cards, one in ten an instance), pans
it on every frame and writes a JSON report (frame interval, canvas work,
shell build and accessibility distributions, late frames, adapter, driver,
transaction cost with and without instance propagation). Release build on
NVIDIA GeForce RTX 4050 Laptop GPU, driver 32.0.16.2147, canvas 928×751:
100 layers 16.7 ms mean interval (p99 21.8); 1,000 layers 115.7 ms (p99
177.0); 5,000 layers 783.6 ms (p99 1065.1, 120 frames). Canvas work p95
2.4 / 5.9 / 32.6 ms; accessibility tree p95 0.6 / 11.4 / 263.1 ms; edits to
the main and to an ordinary layer cost the same (p95 10.2 vs 9.3 ms at
5,000). The interface, not Vello, limits large scenes. Reports in
`replica/benchmarks/`, analysis in `docs/benchmark.md`. An earlier run at
1,000 layers gave 74 ms mean (machine-state noise).

`scripts/package.ps1` written; PowerShell parser reports no errors; its
license walk, replayed with Node on `cargo metadata`, finds 503 linked
crates, 22 without a license file (all MIT/Apache-2.0, covered by
`licenses/`). Not run, per the user's rule. Release `designer.exe` has PE
subsystem 2 (GUI, no console), `designer-mcp.exe` 3 (console). Fork guide,
release procedure and `replica/release-review.md` (not releasable yet)
written. `scripts\verify.ps1`: exit 0 (222 tests).

## 2026-12-21 — Interface performance with large scenes

The layers panel now builds only the rows in view (`gpui::uniform_list`,
rows wrapped to span the panel); the accessibility tree is rebuilt only when
its inputs change (content generation, session revision, page and the
snapshot without the page); raise/lower availability is computed only for
the selected layer (it walked the tree for every layer). The list keeps its
keyboard context when the focused row scrolls out: the wheel moves focus to
the list, and arrows continue from the selected layer.

Exercised in the release app on a 1,000-layer scene with simulated input:
rows span the panel; click selects; ↓ moves Título → Contorno → Punto;
End scrolls to and selects the last layer; after Home and a 30-tick wheel
scroll, ↓ selects the next layer and scrolls back to it (this failed before
the focus fix: the arrows did nothing). Release benchmark, RTX 4050 Laptop
(display at 144 Hz during these runs): mean interval 7.0 / 6.9 / 19.0 /
33.8 ms at 100 / 1,000 / 5,000 / 10,000 layers (was 116 ms at 1,000 and
784 ms at 5,000); accessibility p95 0.01 ms (was 263 ms at 5,000); canvas
work p95 19.6 ms at 5,000 now sets the pace. `scripts\verify.ps1`: exit 0
(222 tests).

## 2026-12-21 — Visual polish: surface tiers and hierarchy

Answer to "todo se ve muy plano". Behavior is unchanged; the look comes from
new tokens in `theme.rs`. Surfaces now have tiers: `app` (recessed window and
field wells), `chrome` (navigation and tool bars), `panel` (side panels and
timeline) and `raised` (tooltips and the active navigation tab, with a soft
offset shadow from the `shadow` token). The accent stays for the active tool
and commands. Selected pages and layers take `selected_soft`, a quiet tint,
and keep the panel's text color. Inactive navigation tabs recede to muted
text. Section titles, the timeline header, settings headings and page titles
are semibold. A border separates Pages from Layers. In the wide layout the
status message moves to the end of the tool bar, so the empty status band
under it is gone; the narrow layout keeps the fixed row. The contrast test
now covers text and muted text on `chrome`, `raised` and `selected_soft`, and
the focus ring on every surface.

Checked in the debug app at 1440×900, dark and light: bars, tabs, tooltip
(Marco), selected page and layer, inspector with a text layer, Preferencias.
Restarted to confirm the canvas still fits the page at launch. One
`hover style already set` panic, caused by setting hover twice on a row while
writing this, was found in the app and fixed before the check.
`scripts\verify.ps1`: exit 0 (222 tests).

## 2026-12-21 — MCP checked against the release build; preview event fix

A stdio MCP client (newline-delimited JSON-RPC, written for the test, not in
the repository) drove the release `designer-mcp.exe --connect` against the
release GUI. It built a simple shop home page on "Página vacía": 6 JPEG
photos from Unsplash (store, sneaker, watch, headphones, instant camera,
sunglasses) added with `add_image_asset` in the same 81-operation transaction
(444 KB) as the 74 layers; a second transaction cleared frame fills; a stale
`expected_revision` returned "revision conflict: expected 0, current revision
is 1"; undo and redo worked; `save_as` wrote a 325 KB `.dsg`; a headless
`--open` of that file was refused while the GUI held it ("document is locked
by another session"); a copy reopened with 6 assets and 74 layers;
`render_snapshot` returned the evaluated page. The GUI showed the
"documento se actualizó desde un cliente MCP" status at the end of the tool
bar and drew the page with its photos.

Interactions were then added the same way: two hidden texts, then
`set_prototype` with 22 states and 40 transitions (card hover lifts the card
and darkens its button; click on "Añadir al carrito" shows "Añadido ✓" and
the cart goes from 2 to 3; the 3 is kept by duplicated states; hover on the
two call-to-action buttons). Choosing the states from the preview list drew
them correctly, but hovering and clicking did nothing: the preview fired
events only on the exact layer under the pointer, which was always a child
(photo, background, text) of the card or button that had the interaction.
`PrototypePreview` now sends pointer events to the hit layer and its
ancestors (leave innermost first, enter outermost first; a click fires on the
innermost layer under both press and release that has a click transition).
New test `events_on_children_reach_the_layer_with_the_interaction` (it fails
without the change). Rechecked in the release app with the saved file:
hover on the watch card, click "Añadir", then hover on the headphones keeps
"Carrito (3)".

`docs/mcp.md` no longer says images, components, styles and auto layout are
unavailable, and documents `render_snapshot`'s parameters, id allocation and
event bubbling. `scripts\verify.ps1`: exit 0 (223 tests).

## 2026-12-21 — Release checks and startup time

Clean checkout: `verify.ps1 -Gpu` on a fresh clone of `6083456`, exit 0, 227
tests, composited probe 6.94 ms mean over 300 frames (RTX 4050 Laptop).

Fork: a clone renamed to "Trazo" through the four constants of `identity.rs`
ran beside Designer. Each had its own title and pipe; a document created
through Trazo's MCP server did not appear in Designer; with only Designer open
Trazo's client failed to connect; Trazo wrote to `%APPDATA%\Trazo` (removed
afterwards). A few messages still named Designer directly; they now follow the
identity module (`4a29aca`).

Startup: the "empty first frame" was a blocked interface thread. In the
release build `Renderer::new` took about 10.5 s (Vello's three antialiasing
modes through FXC, inside `block_on`) and the first render landed 13 to 17 s
after launch. With area antialiasing only and the GPU prepared on a background
thread, the interface renders at about 0.6 s and the canvas at about 4.3 s
(two runs). `RefCell already borrowed` was separate: a backtrace showed UI
Automation pumping a `WM_PAINT` inside the first draw; the vendored GPUI now
suspends drawing while the adapter starts, and the message is gone. The zoom
label stayed at "—" because its refresh was requested while drawing; it now
asks for the next frame. Checked with window captures and no input at all.

Inspector tooltips: no defect. A trace showed that computer-use's simulated
pointer enters and leaves the window without delivering `WM_MOUSEMOVE`.
Messages posted to the window show the tooltips of Visible, Bloqueada, Sin
relleno, Añadir trazo and the style button.

`gpui-0.2.2-designer.patch` was regenerated against the pristine crate; the
old file lacked the accessibility changes.

`scripts\verify.ps1` with these changes: exit 0.

## 2026-12-21 — Logo and start screen

Requested by the user. The logo is an original drawing: a D traced as a vector
path with two square anchors and an active node. `logo.svg` serves 32 px and
up, `logo-small.svg` the small sizes; `examples/app_icon.rs` writes
`logo.ico` (16 to 256 px), embedded as resource 1, which GPUI uses for the
window.

The start screen covers the window until the GPU is ready, then fades in
180 ms; it is not shown in benchmarks. Checked in the debug app with window
captures: executable, title bar and navigation icons; start screen in dark at
1440x900 and light at 390x844; the editor after it; a click and a key posted
to the window skip it while the canvas is still being prepared.

`scripts\verify.ps1`: exit 0 (224 tests).

## 2026-12-21 — First user test: Esc, pages, panel sizes, cart window

The user reported that Esc does not leave point editing. A trace of the key
dispatch showed the context `[Shell, TextField]` after any canvas click: the
canvas always tracked the text focus handle and carried the `TextField` key
context, where Esc, Delete, Backspace and Shift+A are unbound. It now does so
only while typing.

Also requested: page creation and deletion (rename added with them),
adjustable panels, and a cart window in the example shop. The shop kept its
22 states and gained two; it lives outside the repository.

Trying the by-hand recipe for a state exposed a second defect: the Visible
checkbox in the preview edited the base layer, not the active state, unlike
position, fill and opacity. It is now a state change with its own reset.

Checked in the debug app with posted window messages and captures: Esc leaves
the points and Delete removes the path; a page is added, renamed and deleted;
the layers, inspector and page list edges follow the drag and the widths are
written to the preferences; the cart opens from its button, closes with its
button and with the backdrop, and shows its other content after adding a
product; a click state that hides another layer, built only with the preview
controls. Checked afterwards: the timeline edge and the double click that resets a
size. Not exercised: Shift+A, which posted messages cannot simulate.

`scripts\verify.ps1`: exit 0 (231 tests).

## 2026-12-21 — Components panel

At the user's request the Components screen is gone: components and styles are
a collapsible, resizable panel under the properties, open by default; its
state and height are preferences. Checked in the debug app with a document
that has one component and one color style: inserting an instance, resizing
and collapsing.

`scripts\verify.ps1`: exit 0 (231 tests).

## 2026-12-22 — Interface redesign

Built from the proposal the user approved in `replica/design/rediseno.dsg`,
drawn with Designer itself. The five sections became three modes (design,
animate, prototype) with a color each; Documents, Import and Settings float
over the project; a plain start opens the last document behind Documents. The
drawing tools are one bar that can be dragged to any edge or left anywhere.
Four color themes, each light and dark; new logo and start screen. The
timeline shows one row per animated property with a ruler, and prototype
transitions got duration and curve controls. Motion follows the system's
animation setting.

A second change to vendored GPUI: truncated text is measured again when its
width changes (see `vendor/README.md`).

Checked in the debug app with posted window messages and captures at 1440 px
and 420 px: the three modes, four of the eight
theme combinations (plum light, sea dark, raspberry light, cream dark), adding keys and dragging
the playhead, creating and trying a click interaction, moving the bar to the
left edge and finding it there after a restart, the Documents, Import and
Settings windows, a new document from a task. Not checked: Narrator/NVDA, other display scales, real
input, and the smoothness of the animations, which captures do not show.

`scripts\verify.ps1 -Gpu`: exit 0 (258 tests; composited probe at a 6.9 ms mean
frame interval).

Opening a page with a long name containing «·» then closed the app: the new
measurement of truncated text reused runs that the first one had shortened.
Fixed in the vendored patch and checked in the app with that same document, at
the default width and while resizing the panel; no automated test covers it.
Empty pages no longer say that they are empty, at the user's request. Verified
again with the same command: exit 0.

## 2026-12-22 — Several layers at once

At the user's request: dragging on the canvas or over the rows of the layers
panel selects several layers; Shift and Ctrl extend the selection. Moving,
properties, order, visibility, lock, duplicate and delete apply to all of them
in one undo step. A property that differs shows «Varios» and typing replaces
it. The layers panel has a line between rows and folds layers with content; a
right-click menu offers the commands in the panel and on the canvas. A frame
with content is now selected with a click before it can be dragged, because a
drag inside it draws the selection box. New operation `duplicate_node`, also
available over MCP.

Checked in the debug app with posted window messages and captures: every
gesture above, the menu on one layer, several and the empty canvas, renaming
with F2, folding with the mouse and the arrows, the opacity of several layers in a
prototype state, and undoing the deletion of
several layers. Not checked: real input, screen readers, and scrolling a long
panel while dragging.

`scripts\verify.ps1 -Gpu`: exit 0 (266 tests). The composited probe ran at 15.5 ms
while test windows were open; repeated alone, twice, 6.9 ms mean.

## 2026-12-22 — Moving layers, groups and pages

Moving one layer was slow in a document with 30 pages and about 16,000 layers:
every mouse event cloned, laid out and validated all of it (41 ms, release).
Versions of a document now share the pages that did not change, and a drag is
worked out once per frame. The same transaction takes 0.2 ms on a page of 339
layers and 4.2 ms on the largest one, of 3,157. Dragging in a release build with
the 144 Hz display: 6.9 ms median frame interval on a page of 3 layers and
18.1 ms on the largest one, above one 60 Hz frame; encoding that canvas is
probably most of the rest, which was not measured apart.

At the user's request: layers change place and parent by dragging them in the
layers panel (the name or a selected row moves, the empty part of a row still
selects a range), Ctrl+G and Ctrl+Shift+G group and ungroup, Ctrl+click takes
any object even inside a group, rows are highlighted from edge to edge, the
canvas color appears while nothing is selected, and pages have a right-click
menu and can be reordered by dragging. Clicking an object in a group now
selects the group; a double click goes in.

Checked in the debug app with posted window messages and captures: dropping a
layer in another frame and undoing it, the line between rows, Esc, scrolling at
the edges of both lists, grouping, moving and ungrouping, double click and
Ctrl+click in groups and in the panel, and renaming, duplicating, deleting,
dragging and recoloring pages. Not checked: real input, screen readers (the
canvas color is not in the accessibility tree), and folded layers opening while
something is held over them.

`scripts\verify.ps1 -Gpu`: exit 0 (273 tests; composited probe at a 7.0 ms mean
frame interval).

## 2026-12-22 — Fonts while typing, color palette, gradients and arranging

Choosing a font for a text that was still being typed failed for every family:
a new text is not in the document until the edit ends, and the change looked for
it there. A press on the properties now ends the edit first, and a text still
empty keeps the choice until it is created.

At the user's request: a palette for fills, strokes, the canvas, saved colors
and prototype states; linear, radial, angular and custom gradients of 2 to 16
colors with their own opacity, where the colors of a custom one are dragged on
the layer; and aligning several layers or laying them out in a centered row or
column with a gap. The `.dsg` format is now schema 8, because an older build
would have dropped the gradients silently; it refuses these files instead.
Gradients are for fills only and are not read from Figma files.

Dragging a layer on the largest page (3,157 layers, release, 144 Hz display):
median frame interval from 20.4 ms to 14.9 ms (95th percentile 18.5 ms). Only
the moving layers are drawn again over a picture of the rest, and moving the
same layers further no longer repeats the transaction (3.4 to 0.25 ms).
Captures while dragging and after dropping differ by at most one color level.

Checked in the debug app with posted window messages and captures: three catalog
fonts, on an empty and on a typed text; the palette on a fill, a stroke, the
canvas, a text and a prototype state; every gradient kind, opacity, moving a
color on the layer, saving and reopening, undo; saving a color; row, column and
gap. Not checked: real input, screen readers (the palette's areas are not
exposed), and other graphics cards.

`scripts\verify.ps1 -Gpu`: exit 0 (295 tests).

## 2026-12-22 — Ten color themes and folding the whole tree

The user approved a color proposal drawn in Designer: the four themes redrawn
and six new ones. A theme now decides its panels and canvas surroundings too,
in light and dark; Crema and Lavanda use a light header where the mode colors
its tab. In dark, buttons use a lighter shade of the mode where the header's
one would sink into the panels. Contrast (4.5:1 for text) is tested for every
theme, mode and brightness. Older builds do not know the new theme names in the
preferences file.

The layers panel has a button that folds the tree down to its outermost layers
and unfolds it when it already is; screen readers get it too.

Checked in the debug app with posted window messages and captures: every theme
in light or dark (not both for each), four of them with another mode selected,
the narrow layout with Crema, choosing a theme in the settings and its
persistence, and the button both ways. Not checked: real input, screen reader
speech.

`scripts\verify.ps1 -Gpu`: exit 0 (297 tests).

## 2026-12-22 — Preview 3 package (not published)

Changelog, README with a new capture, tester notes and release notes completed;
version `0.1.0-preview.3`. `scripts\verify.ps1 -Gpu`: exit 0 (297 tests) on the
tree of `de39f35`. `scripts\package.ps1` built the zip from that commit
(SHA-256 `ec525c17039bde32b972861e1cb8c8f1cd5a39eee85d6205a564903f872b006d`,
no missing licenses). Extracted to an empty folder: every checksum matches,
`designer.exe` opens the start window and `designer-mcp.exe` lists its tools
and reports schema 8.

The access violation on closing is a known limitation in the notes. Six plain
closes of the packaged executable, without editing, ended normally, so they do
not reproduce it.

## 2026-12-22 — Closing crash, direct editing on the canvas and English

**Closing crash.** Four crash dumps pointed at `d3d12.dll` after it was
unloaded: the last wgpu device went away before the shared fences did. It
happened only when closing with unsaved changes and discarding them, because a
plain close never drops the workspace. The canvas now keeps the device alive.
`scripts\check-close.ps1` edits, closes and discards in the real executable:
preview 3 ended with `C0000005` 3 of 3 times and the fixed build with 0, 12 of
12. A unit test cannot catch it, since test programs link the library.

**Canvas.** Resizing by corners and edges, lining up with neighbours and the
parent frame with distances, and copy, cut and paste. Rotation was left out: it
changes the file format, the renderer, hit testing, layout and import.

**English.** Every interface text has both languages, chosen in the settings.
The sample document stays in Spanish.

Dragging on the page of 3,157 layers (release, 144 Hz display): median frame
interval 14.5 and 15.6 ms in two runs, as before (14.9 ms). Gathering what to
line up with takes 0.3 ms once per drag, and finding the lines under 0.01 ms.

Checked in a release build with posted window messages and captures: resizing by
a corner, lining up with the distance, pasting on the same and on another page,
the settings and the right-click menu in English. Not checked: Shift, Alt and
Ctrl while dragging, pasting between two windows, and real input.

`scripts\verify.ps1 -Gpu`: exit 0 (307 tests).

## 2026-12-22 — Import of a real Figma design

A shop design (3 pages, 2,938 layers, 411 instances, 11 text styles) was read
through Figma's plugin API, rewritten in the layout of the REST API and imported
with `import_figma_json`. It is not a file from the REST API itself.

- Kept: all layers, with the same position and size within 1 px; all 1,101 texts
  and 1,068 text style links; all 380 solid fills of non-text layers; all 411
  instances linked to their components.
- Reported as lost: 377 vector shapes, 124 image fills, 18 wrapping layouts, 17
  rotations, 5 layers with effects.
- Lost without a warning: radii of 145 frames, components and instances;
  one-sided borders of 97 layers; underlines; page color; missing fonts.
- Changing the opacity of one frame afterwards moved or resized 1,016 layers.
  With the 18 wrapping layouts taken out of the source it was still 1,005, by
  instances going back to the sizes of their component.

Compared side by side in the application: the catalog and one product screen.
Four import warnings that were still only in Spanish now have English.

`scripts\verify.ps1`: exit 0 (302 tests, without the graphics ones).

## 2026-12-22 — A faithful Figma import

The same shop design, with its 10 pictures in a folder beside it.

- The first edit moves 0 layers and changes only the edited one (before,
  1,016). Instances record their own sizes, places, shapes and swapped layers,
  and an instance inside another is linked through the outer one.
- 377 of 377 vectors and 124 of 124 pictures are drawn; corners, one-sided
  borders and page colors are kept.
- 2,926 of 2,938 layers are within 1 px of Figma. The other 12 are rotated
  pictures, placed straight with their real size instead of that of the box
  around them.
- A first version gave up 158 auto layouts because Figma counted the border as
  space. Turned into padding, 139 work as they are and 19 with a fixed size. The
  18 wrapping ones are left out.
- Still reported as lost: 17 rotations, 5 layers with effects, 6 long names.

Compared side by side with Figma in a release build: the catalog and a product
screen, equal except for the fonts, which are not installed here, and an
underline that the test file does not carry. Files from the REST API itself are
covered only by small hand-written tests, not by a real download.

`scripts\verify.ps1 -Gpu`: exit 0 (321 tests). A first run stopped because the computer ran out
of memory while compiling; with `CARGO_BUILD_JOBS=4` it did not.

## 2026-12-22 — A second font catalog

Fontsource was added beside Google Fonts for the families that Google does not
have. Fontshare was left out: 64 of the 100 families it lists have a license of
its own, and nothing was found to confirm that it allows fonts to be embedded in
documents, as Designer does.

- 386 families are not from Google, all under open licenses. The 59 variable
  ones are not offered: 50 have no file for a single weight. Of the other 327,
  one has no files at all and says so when chosen.
- A WOFF file answered for the 335 families that list files. Some do not have
  the TrueType file they announce, and that error took 5.5 s, so WOFF is asked
  for first and unpacked here.
- Files are downloaded six at a time over shared connections, for Google Fonts
  too. The network test (two lists and four families) went from 150 s to 12 s.
- Embedded fonts are now found by the name they were chosen with: "Geist Sans"
  is "Geist" inside its files and would have been drawn with another font.
- Families stop at 24 MB, regular and bold first. Four large Chinese ones
  weigh more than the 16 MB allowed for one file and cannot be added.

Checked in a release build with posted window messages: searching "geist" lists
both catalogs, "Geist Sans" was drawn within 3 s of choosing it, and with Google
Fonts out of reach once, Fontsource still worked. That test also showed that a
text kept the width of the font it had before, with either catalog, because it
was measured before the new one was available; it is now registered first.

`scripts\verify.ps1 -Gpu`: exit 0 (323 tests), and the network test on its own.

## 2026-12-22 — Figma `.fig` files

Designer reads the `.fig` file that Figma saves (File > Save local copy) and
hands it to the same importer as the JSON. The format is not documented; it was
worked out from four real files (format versions 101, 106 and 110), which are
not in the repository. Each file carries its own schema, and only the fields
the importer needs are decoded. `ruzstd` was added to unpack them.

- One design had been imported as JSON before: its 2,938 layers came out with
  the same place, size, fill, text and layout. The `.fig` also has 390 hidden
  layers that the JSON lacked, so 195 more copies stay linked to their
  component. One border color differs: the `.fig` uses the value of its variable
  and the JSON had an older one.
- 3,328 layers take 0.31 s, and files of 436, 121 and 40 layers under 0.04 s.
- Gradients are imported too. Radial ones that are stretched or off center are
  approximated with bands, and reported.
- Over MCP, no layer of the four files moved after editing their top layers.
- Through the Import screen of a release build, with the Windows file dialog,
  two of them were compared with the picture that Figma stores in the file; a
  third one was compared after saving it as `.dsg`. The differences are the ones
  reported: blurs and shadows, some turned layers, text with several styles
  and fonts not installed. Dropping a file on the canvas was not tried by hand.
- Tests build tiny `.fig` files: components with overrides and properties,
  variables, text styles, vectors, pictures, and damaged or foreign files.

`scripts\verify.ps1 -Gpu`: exit 0 (336 tests).

## 2026-12-22 — Security and duplication review

The code that handles files, the network, the clipboard and the MCP pipe was
read, the rest was searched with a script for repeated and unused code, and
the locked dependencies were compared with GitHub's advisories.

Fixed:

- `zip` 2.6.1 had three advisories (GHSA-m665-v7pm-7grj, GHSA-q7v9-x93c-xqv3,
  GHSA-8hxf-qr8p-62x4); it is now 9.10.1. Designer never extracts to disk.
- A small `.dsg` could unpack to many gigabytes: pictures and fonts now share
  a limit of 512 MB, also when saving.
- Miniatures decoded every picture at full size. They now hold copies of 640
  pixels at most, made in the background with a limit of pixels, and free
  their graphics memory. With a document of eight 24 MP photos among the
  recent ones, the peak of private memory went from about 3.0 GB to 0.8 GB.
- Pasting a layer placed extremely far away never ended.
- Checking a document with many tracks or state changes took quadratic time.
- Font downloads refuse plain HTTP, also after a redirect. The MCP client does
  not let the server of the pipe act as the user. `save_as` over MCP only
  writes `.dsg` files, so it cannot replace others.
- A client that left at once could stop the MCP pipe until the next start, and
  both ends had different size limits.

Repeated code was joined in the session history, track checks, accessibility
buttons, the fill section and the button that deletes a style.
`is_composing`, `opacity_percent` and `between_prototype_states` are only used
by tests and are kept for later.

Left as it is: `grid` 0.18.0 (GHSA-38c5-483c-4qqp) comes through the `taffy`
of the vendored GPUI. The overflow needs a grid of a size the interface never
asks for.

Release build before and after, 10,000 layers: frame median 24.1 and 23.9 ms,
and an edit 13.9 and 11.2 ms.
Documents of earlier versions open. With the real app, 20 clients left the
pipe and it kept working; two `.fig` files were imported and edited without
moving a layer.

`scripts\verify.ps1 -Gpu`: exit 0 (339 tests).

## 2026-12-22 — Dragging pictures, shadows and blurs

Two faults found by the user while trying the imported files:

- Pictures vanished while dragging. A scene with only plain colors, like the
  one of the selection marks, made Vello drop the texture that holds the
  pictures while its cache believed they were still there. Every scene now
  starts with an invisible gradient. The GPU test failed before the fix.
- A layer dragged out of a clipping frame was hidden by it. It now goes to the
  frame under the pointer or to the page. Dragging a part of an instance moves
  the whole instance.

Shadows and blurs: model, `set_effects`, instances and overrides, prototype
transitions, canvas, properties, color palette and Figma import. Shadows of
frames, rectangles and circles with a fill are drawn by Vello; the rest are
small pictures blurred by a compute shader and kept until their content
changes. A GPU test compares both ways: Vello 0.12 blurred less than asked, by
the square root of two, and half a pixel aside; both are compensated.

Checked in the real app with a page of every kind and with four real files,
which bring 5, 84, 17 and 23 effects. Preparing the effects takes 50 to 140 ms
in the first frame, about 10 ms when a blurred background changes and less than
0.1 ms when nothing does. With 10,000 layers and no effects the frame median
went from 24.3 and 24.9 ms to 25.8 and 25.7 ms: about 4 % slower.

`scripts\verify.ps1 -Gpu`: exit 0 (348 tests).

Not covered: effects cannot be animated, spread does nothing on text, vectors
and groups, and miniatures only show the shadows of opaque boxes.

After the user tried it: strong blurs showed the few pixels they are made of.
They are now enlarged on the GPU along a curve (cubic B-spline) to at least 24
pixels per deviation, with less than one level of noise against bands. A GPU
test measures how sharply the slope turns: 2.0 before, 0.9 after. The numbers
of effects can be dragged by their name like the other properties.

## 2026-12-22 — Preview 4: a strong blur spoiled the ones near it

Found when starting the packaged executable. A strong background blur sees the
glass panes near it, asked for their pictures with few pixels and replaced the
sharp ones of the page until the next redraw. The picture of a picture now
takes a sharper one when there is one. The GPU test differed by 28 levels
before the fix and by 1 at most after it.

## 2026-12-22 — Preview 4 package (not published)

Version `0.1.0-preview.4`. `scripts\verify.ps1 -Gpu`: exit 0 (350 tests) on the
tree of `fcef1a4`. `scripts\package.ps1` built the zip from that commit
(SHA-256 `ca0b71f737f0ef4789d02149b01bcf1a110c0d9b471d02300a5d24069a4f821d`,
no missing licenses). Extracted to an empty folder: every checksum matches,
`designer.exe` opens the start window and a document with glass, whose blur was
changed by dragging, and `designer-mcp.exe` lists its 10 tools.

## 2026-12-22 — Trial of our own interface layer (`designer-ui`, not in use)

Branch `claude/ui-engine`, written by Claude. `designer-ui` offers the part of
GPUI that a panel, a text field, a list and a canvas need, with the same names.
One probe is built with each library; the only change is the line
`extern crate designer_ui as gpui`, plus the module that hands over the canvas.
The probe uses the real text field and theme of Designer. The application still
uses GPUI.

RTX 4050 Laptop at 144 Hz, 1440 x 900, everything moving, two runs each, one at
a time. CPU is time per frame in the last three seconds.

| Layers | Library | First canvas frame | Median | p99 | CPU per frame | Private memory |
| --- | --- | --- | --- | --- | --- | --- |
| 1,000 | GPUI | 1334, 979 ms | 6.99, 7.00 ms | 8.86, 8.96 ms | 3.88, 3.72 ms | 670, 666 MB |
| 1,000 | own, Direct3D 12 | 736, 794 ms | 6.97, 6.95 ms | 8.08, 9.68 ms | 3.74, 5.16 ms | 627, 627 MB |
| 1,000 | own, Vulkan | 1018, 531 ms | 7.03, 6.97 ms | 12.62, 7.88 ms | 6.85, 3.90 ms | 656, 653 MB |
| 10,000 | GPUI | 1471, 1040 ms | 17.83, 17.82 ms | 20.65, 20.35 ms | 18.21, 18.27 ms | 721, 691 MB |
| 10,000 | own, Direct3D 12 | 788, 717 ms | 18.44, 18.28 ms | 20.13, 19.61 ms | 18.47, 18.39 ms | 654, 653 MB |
| 10,000 | own, Vulkan | 580, 604 ms | 18.59, 18.60 ms | 20.65, 21.61 ms | 18.35, 18.83 ms | 681, 681 MB |

At 1,000 layers the screen sets the pace. At 10,000 the new layer is about 3 %
slower. Dedicated GPU memory, sampled once: GPUI 487 MB, own 445 MB.

All rows have `dxcompiler.dll` (from the Windows SDK) beside the executable.
Without it wgpu falls back to the old compiler, and the first canvas frame took
3.5 and 6.1 s with GPUI and 3.2 and 3.3 s with the new layer. The application
would gain the same by shipping that library, whatever happens with GPUI.

Tried in both windows with posted messages: typing `ñú 12` with a dead key,
deleting, wheel (both stop at row 9), hover, clicks, the shadowed bar over the
canvas, and the accessibility tree through UI Automation. In the new one also
the button pressed through UI Automation and resizing the window.

Worse than GPUI: light text on dark looks thinner; winit 0.30.13 panics when a
dead key is posted together with its release (`keyboard.rs:161`), which GPUI
survives and a real keyboard should not cause.

Not tried: input methods with candidates, the emoji panel, other display
scales, other computers, a screen reader, device loss. Not built: key bindings,
observers and tasks, images and icons, tooltips and overlays, scrolling boxes,
file dialogs, dropped files, and canvas effects.

`scripts\verify.ps1`: exit 0 (368 tests, 10 ignored because they need a GPU).

## 2026-12-22 — The whole application on `designer-ui` (behind a switch)

Branch `claude/ui-engine`, written by Claude. GPUI stays the default. To build
with our own engine:

    cargo build --release -p designer --no-default-features --features own-engine

No view changed. What depends on the engine is in `crates/designer/src/engine`:
where the canvas gets its GPU, where it draws, and how a frame reaches the
window. With `designer-ui` the canvas uses the device and the Vello renderer of
the window. The page is kept in a texture under the interface, so moving the
pointer over a panel does not draw the page again.

`designer-ui` gained actions and key bindings, observers, tasks and timers,
drawings and pictures, paths and gradients, scrolling boxes, anchored panels,
tooltips, questions, file dialogs, dropped files, double clicks, focus of its
own for controls, and the same clipboard formats as GPUI.

Both builds were driven with the same posted messages and their windows
compared: design, animate and prototype modes, layer selection, color picker,
number field, documents and settings windows, context menu, dragging a layer,
and four blurred glasses. In the design screen 0.19 % of the pixels below the
header differ by more than 60 of 255. The accessibility trees have the same 82
elements. Only in the new one: undo, duplicate, typing a text layer, the
recovery question with the keyboard, the light theme, the narrow layout,
resizing, and the wheel over 100 layers. `Ctrl+O` disabled the window, as a
file dialog does; choosing a file was not tried.

Fixed on the way: animations stopped when nothing else happened, texts broke
into lines where GPUI keeps one, a press could be lost after a late notice that
the pointer left, a black strip beside the canvas (Vello clears whole tiles
with `Compose::Clear`), and thin letters.

RTX 4050 Laptop at 144 Hz, 1440 x 900, one at a time:

| Layers | Engine | Median | p99 | Canvas work, median |
| --- | --- | --- | --- | --- |
| 1,000 | GPUI | 7.01, 6.95 ms | 8.93, 9.11 ms | 2.15, 2.28 ms |
| 1,000 | own | 7.01, 7.01 ms | 8.04, 8.58 ms | 1.93, 1.94 ms |
| 10,000 | GPUI | 22.82, 22.36 ms | 24.79, 25.68 ms | 17.90, 17.42 ms |
| 10,000 | own | 20.33, 21.71 ms | 22.64, 23.66 ms | 16.42, 17.73 ms |

These are `--benchmark` with 300 frames, two runs each, both with
`dxcompiler.dll` beside the executable. Private memory with the sample
document: GPUI 664 MB, own 623 MB. Still, both use almost no processor (0 to
16 ms in 6 s, and one run of GPUI with 219 ms). Starting costs both about 2.5 s
of processor; GPUI without that library took 12.3 s in one run, so that gain
comes from the library and not from the engine.

Not tried: tooltips on screen and dropping real files (both have tests without
a screen), copying and pasting layers, input methods with candidates, the emoji
panel, other display scales, other computers, a screen reader, device loss.
Known: the questions over the window are not in the accessibility tree, some
labels are one pixel lower than with GPUI, and the panic of winit with posted
dead keys is still there.

`scripts\verify.ps1`, which now checks the application with both engines: exit 0
(521 tests, 10 ignored because they need a GPU; those of the application count
twice). `-Gpu` was not run.

## 2026-12-22 — What was left to try of `designer-ui`

Branch `claude/ui-engine`, by Claude. All in the real application, built with
`own-engine`; GPUI is still the default.

Work as they are: copying and pasting a layer, a tooltip under the real
pointer, choosing a file to open and to save, playing an animation, closing
with unsaved changes.

Found and fixed:

- An emoji written by another program was lost, because winit drops characters
  that come in two halves. They are now read from the messages of Windows, in
  `designer-gpu-bridge`. GPUI did not have this fault.
- With both engines, closing while a text was being written lost it without a
  question. Closing and opening finish the text first. Tried with both.
- Questions are in the accessibility tree, with their answers, places and
  focus. Read, cancelled and accepted through UI Automation.
- Texts in the list of pages were one pixel low: positions are now rounded from
  the container, as GPUI does. In the design screen 0.13 % of the pixels below
  the header differ by more than 60 of 255 (0.19 % before).

Tried only in part:

- Dropping a file: a picture landed under the pointer, but the notice of Windows
  was put in by a temporary build. Simulating the drag itself failed with GPUI
  too, and hung once.
- Scales of 125, 150 and 200 %: forced by a temporary build on a screen of
  100 %, not by moving the window between screens.

One run each of `--benchmark` with 300 frames, median and p99. 1,000 layers:
own 7.04 and 7.77 ms, GPUI 7.01 and 8.62 ms. 10,000 layers: own 19.98 and
22.17 ms, GPUI 21.63 and 25.28 ms.

Not tried: the emoji panel itself, input methods with candidates, a screen
reader, other computers, device loss. The panic of winit with posted dead keys
is still there.

`scripts\verify.ps1 -Gpu`: exit 0, 532 tests. The ten that the first pass
ignores include the nine that need a GPU, which ran and passed after it.

## 2026-12-22 — `designer-ui` by default, and what happens without a GPU

Branch `claude/ui-engine`, by Claude. `designer` is now built with `own-engine`;
GPUI is `--no-default-features --features gpui-engine`, and `verify.ps1` and CI
check both.

Fixed:

- A dead key whose press and release were posted at once ended the program
  inside winit. The late mark is now dropped. `á`, `amó` typed with messages.
- After losing the graphics device the window makes another one and the canvas
  begins again on it. For ten seconds it only looks for a graphics card; then
  Windows draws with the processor.
- `check-close.ps1` also answers the question inside the window. Six closes with
  this engine and two with GPUI: all ended with 0.
- `clipboard-win` is under BSL-1.0 and has no license file; without its text
  `package.ps1` would have stopped. The package itself was not built.

Tried in the real application, with a temporary build that provokes what cannot
be provoked from outside: removing the Direct3D 12 device, destroying it, three
seconds and more than ten without any card, WM_DPICHANGED to 150 %, composing
and writing Japanese through the input handler, and drawing only with the
processor (usable but slow: many seconds of processor for the first frames, none
at rest). With the ordinary build: maximizing, minimizing and 300 changes of
size (633 MB before and after).

Not tried: losing the device with GPUI, real typing of accents in this round
(the computer was in use), lists of candidates, the emoji panel, a screen
reader, two screens with different scales, other computers. Letters posted all
at once, press and release, are lost by winit; keys from a keyboard are not
affected as far as its code shows.

`scripts\verify.ps1 -Gpu`: exit 0 (532 passed, 0 failed, 10 ignored; the ignored ones that need a GPU ran and
passed after it). `scripts\soak.ps1` is new; its first figures for this engine were
of a window that nobody sees and are not kept. The good ones are in the next
entry.

## 2026-12-22 — `designer-ui`: independent windows, one card, styled text

Branch `claude/ui-engine`, by Claude. What limited the engine:

- A change draws again only the windows whose last frame used what changed. Each
  window has its own next frame and its own work left for later, which before
  was done by whichever window came first.
- All windows share one device and one renderer (`gpu.rs`), also after losing it.
- Several fonts, weights and colors in one line, underlines (straight and wavy),
  lines through a text and colors behind it. The application does not use them
  yet, so they are only covered by tests.
- `window.rs` went from 1,466 lines to 380 and six modules. `docs/interface-engine.md`
  explains the parts. Tests of the crate: 27 to 36.

`scripts\verify.ps1 -Gpu`: exit 0, 541 passed.

Real application, with a temporary build that opens two windows and counts
frames: what happened in one drew only that one; removing the device brought
both back; closing one left the other. `check-close.ps1`, twice with each
engine: ok.

`soak.ps1`, same seed, half a minute each. It sent its messages to a hidden
window of winit at first; that was corrected and these are from the visible one:

| | This engine | GPUI |
| --- | --- | --- |
| Memory at the end | 637 MB | 761 MB |
| Median answer | 0.2 ms | 0.3 ms |
| p99 answer | 13.8 ms | 7.7 ms |

The p99 is the wait for the screen: with a temporary build that does not wait it
is 7.3 ms. Dragging and typing answer sooner than with GPUI; resizing and
changing mode, later. The runs of thirty minutes are in the next entry.

The proposal for projects in tabs and workspaces is `propuestas/workspaces.dsg`,
made through `designer-mcp`. Its nine pages, four animations and prototype were
tried in the application. It waits for approval; nothing of it is programmed.

## 2026-12-22 — Thirty minutes of use, and several projects in a window

By Claude. `soak.ps1`, thirty minutes, both engines at the same time on the same
computer and, near the end, with compilations running. The times are a guide and not a
clean comparison:

| | `designer-ui` | GPUI |
| --- | --- | --- |
| Actions | 74,744 | 78,757 |
| Memory at the end | 721 MB, +35 | 1,032 MB, +120 |
| Median, p99, worst answer | 0.3, 18.5, 164.4 ms | 0.4, 21.0, 621.1 ms |
| Result of the script | ok | fails: more than 60 MB of growth, one line in the log |

That line is the MCP pipe, which the other program held; it is not a fault of
GPUI.

Branch `claude/workspaces`: the approved proposal, first part. The state of a
document is exchanged with the one on screen, without copying it. Work that ends
late (saving, recovery copies, choosing pictures, fonts) goes to the project
that asked for it.

Tried in the real application, in Spanish: 30 projects, both bars, dark; the
top bar in light and 390 pixels wide; reordering, the menu of a tab, `Ctrl+Tab`,
`Ctrl+W`, saving from the question, the setting; ending the program by
force with two changed projects and recovering both; closing the window,
cancelling, and discarding one by one. Fixed on the way: the close button
covered letters of narrow tabs, a long path left the box of the recovery
question, and closing the window spoke of closing a tab.

RTX 4050 Laptop, 1440 x 900, longest time without an answer when changing
project:

| Open | Median | Worst | Private memory |
| --- | --- | --- | --- |
| 5 small | 7.1 ms | 8.0 ms | 686 MB |
| 20 small | 8.2 ms | 10.9 ms | 689 MB |
| 2 of 10,000 layers | 48.6 ms | 50.5 ms | 713 MB |

With nothing open it is 679 MB.

Found, older than this work and not fixed:

- Of eight pictures of 24 megapixels on screen only two are drawn. Vello puts
  all of them in one texture of 8192 pixels a side and skips what does not fit.
- 200 edits of a page of 10,000 layers take 863 MB of history: each keeps a copy
  of its page.
- Every layer of a page is encoded on each frame, also outside the view.

The question of a warning now starts on its last answer, so Enter saves or keeps
instead of discarding. A tab being dragged is drawn over the others. With GPUI:
both `Ctrl+Tab` and dragging a tab of the top bar.

`check-close.ps1`, twice with this engine: ok. `scripts\verify.ps1 -Gpu`: exit 0.

Not tried: the English texts on screen, a screen reader, pressing the middle button.
Several windows and moving a tab to another one are not made.

`--benchmark` before and after the tabs, plugged in and with nothing compiling,
median and p99, two runs of 300 frames:

| Layers | Before | After |
| --- | --- | --- |
| 1,000 | 6.94, 8.10 and 7.97, 18.60 ms | 6.99, 6.90 and 9.71, 12.14 ms |
| 10,000 | 27.63, 27.69 and 38.22, 38.20 ms | 28.02, 28.63 and 41.10, 41.81 ms |

The frame is about 2 % slower with 10,000 layers. Editing an ordinary layer
there took 17 ms instead of 14 (means of three runs), and one of a main
component 14 instead of 15; that code did not change, so the cause is not known.
The build of before gave 20 ms per frame in the earlier entries and gives 28 now:
the computer was slower this time, and figures of different days do not compare.

## 2026-12-23: only what is in view is drawn

By Claude, on `claude/culling`. A frame no longer copies or encodes the layers out
of view (`designer-render/src/visible.rs`). What a layer paints out of its box
counts: outlines, shadows, blurs, letters and curves; in doubt it is drawn. With
a layer that blurs what is behind it the whole page is listed as before, and
then what is not seen is left out.

`--benchmark` has `--zoom PERCENT`. RTX 4050 Laptop, 1440 x 900, 10,000 layers,
plugged in, builds alternated, two runs of 200 frames, own engine:

| View | Before, median and p99 | After, median and p99 |
| --- | --- | --- |
| Zoom 50 % | 32.4, 28.1 and 42.2, 42.7 ms | 7.8, 7.6 and 9.9, 9.7 ms |
| Zoom 100 % | 27.8, 27.7 and 41.9, 41.1 ms | 6.9, 6.8 and 8.5, 9.5 ms |
| Zoom 400 % | 27.9, 28.4 and 41.3, 46.8 ms | 6.9, 6.9 and 8.7, 8.6 ms |

About 6.9 ms is the 144 Hz screen; the work on the canvas goes from 23 to about
1 ms. With everything in view there is nothing to leave out: listing the page
goes from 2.1 to 2.3 ms, measured apart, out of frames of 28 ms.

A test draws 84 views of a page with layers that paint out of their boxes, with
and without this, and every pixel is the same. Leaving out by the box alone, to
try the test, makes it fail.

`scripts\verify.ps1 -Gpu`: exit 0.

## 2026-12-23: pictures in blocks

By Claude, on `claude/image-tiles`. `designer-render/src/pictures.rs` is the only
place that holds decoded pictures, and all the windows share it. Two threads read
them; each has levels of half the size of the one before, and a scene uses the
one that fits its zoom, in blocks of 512 pixels, only those in view. While one is
read a grey box is in its place. The levels not used lately go when they pass
256 MB. Tests and exports read in place, so they never draw the box.

Pictures of 24 megapixels, app of the release profile, own engine:

| | Before | After |
| --- | --- | --- |
| 2 pictures: drawn, pause on opening, memory | 2, 220 ms, 1,359 MB | 2, 10 ms, 686 MB |
| 8 pictures: drawn, pause on opening, memory | 2, 765 ms, 1,557 MB | 8, 11 ms, 679 MB |
| 8 pictures: zooming to about 2,100 %, highest memory | not measured | 912 MB, then 702 |
| 20 pictures: drawn, pause on opening, memory | not measured | 20, 12 ms, 718 MB |
| 20 pictures: zooming to about 2,100 %, highest memory | not measured | 1,156 MB, then 970 |

One run of each. With nothing open the app is 679 MB. The longest pause while
zooming with 20 was 18 ms among those noted, one every ten steps. The first
figures of the zoom, 1,217 MB with 8, showed that a level just read counted as
used although a smaller one was wanted; that is fixed.

Seen in the window at 2,104 %: sharp, with no seams. A test compares the blocks
with the whole picture at seven zooms.

`--benchmark` with 10,000 layers, one run of 200 frames, before and after: 19.85
and 19.79 ms with everything in view; 7.05 and 7.04 at 50 %; 6.98 and 7.01 at
100 %; 6.98 and 6.99 at 400 %. The p99 at 400 % was 8.60 and 9.88.

A scene has at most 128 blocks: with more, as on a 4K screen full of pictures,
some are drawn with the next smaller level.

`scripts\verify.ps1 -Gpu`: exit 0, 579 passed, 0 failed, 13 ignored.

## 2026-12-23: history that shares layers

By Claude, on `claude/shared-history`. The layers of a page are held by shared
pointers (`SharedNode`), so a step of the history copies the layer that changed
and the ones around it, and shares the rest. The files and the MCP replies are
the same as before. Layouts, styles, components and prototype states write only
where something changes, and what they leave equal is shared again.

App of the release profile, own engine, 200 changes of color by MCP in a page of
10,000 layers, one run of each:

| | Before | After |
| --- | --- | --- |
| Memory they add | 853 MB | 23 MB |
| Each edit, median and p99 | 33.6 and 42.0 ms | 32.8 and 38.5 ms |

The first version drew slower, 16.5 to 16.9 ms on the canvas with everything in
view, because the page was walked twice in each frame. It is walked once now.
`--benchmark` with 10,000 layers, medians of two runs of each, before and after:
20.0 and 20.1 ms with everything in view; 7.03 and 7.03 at 50 %; 7.03 and 7.00 at
100 %; 7.01 and 6.93 at 400 %.

In the app, 60 changes of three kinds undone and done again gave the same
document at each point that was compared.

`scripts\verify.ps1 -Gpu`: exit 0, 581 passed, 0 failed, 13 ignored.

## 2026-12-23: several windows

By Claude, on `claude/windows`. Each window is a workspace: its projects, their
order, the active one, its size and an optional name are kept in
`workspaces.json`, next to the preferences. All the windows are of one process,
which also answers the assistants, for the window used last. Starting the program
again asks the one that is running for a window.

Tried in the app of the release profile, own engine, with a data folder for tests:

- a second start opens a window in the first process; with a file, it is a tab of
  the window used last;
- a tab goes to a new window and back with its undo and its unsaved changes;
- a file open in another window brings that window to the front;
- a workspace is named, closed and opened again from its card, and taken off the
  list; its files stay;
- after killing the process the last workspace comes back;
- a file that is gone keeps its tab, with a message; a damaged list is put aside
  as `workspaces.damaged.json`;
- closing the second window with unsaved changes asks first, and Escape keeps it;
- both project bars, light and dark; a change of theme reaches the other window.

One run: 657 MB with one window and 699 MB with two; 700 and 703 MB before and
after opening and closing 20 windows, with the same number of GDI and USER
objects. A window opened in 162 ms.

`--benchmark` with 10,000 layers, the version before the culling and this one,
one run of 200 frames, median and p99 in ms:

| View | Before | Now |
| --- | --- | --- |
| Everything | 19.95 and 22.52 | 19.94 and 21.88 |
| 50 % | 19.72 and 21.98 | 7.02 and 8.05 |
| 100 % | 20.41 and 22.94 | 6.94 and 8.66 |
| 400 % | 26.38 and 38.83 | 6.97 and 8.71 |

In a second run the computer was slower: 27.27 and 26.62 with everything in view,
26.38 and 7.43 at 50 %. Not tried: a screen reader, and screens of different
scales.

`scripts\verify.ps1 -Gpu`: exit 0, 591 passed, 0 failed, 13 ignored.

## 2026-12-23: export, and smoother curves

By Claude, on `claude/export`. A page or a layer goes to PNG or SVG through one
module of `designer-render`, used by the window, by the pipe and by the MCP server
without a window. Pictures are drawn in blocks of 1,024 pixels, up to 16,384 a side.

Tried in the app of the release profile, own engine, with a data folder for tests:

- an SVG by the save dialog, and three sizes of a transparent layer to a folder;
  the second time they are named "... 2" and nothing is overwritten;
- both menus, the shortcut, light and dark;
- the SVG and the PNG of the same page in Edge: 0.24 % of the pixels differ by more
  than 8 levels with outlined text and 0.44 % with editable text, all on edges;
- the page of 10,000 layers: 0.08 s for the picture of an assistant, 0.25 s for a PNG
  of 3,894 pixels, 0.03 s for the SVG;
- `render_image` and `export_file` with `designer-mcp` alone: pictures, files, and an
  error for unknown pages and layers, sizes too large, other extensions and files
  that exist.

The comparison showed two faults of the canvas, corrected: the place of the first
color of a gradient was ignored, and transparent colors were mixed premultiplied.

**Memory.** The first export adds about 70 MB (689 to 760), 64 of them memory shared
with the graphics card. It does not grow with more: 760, 762 and 764 MB after each of
three rounds of five pictures. But it is not given back either: 759 MB after 70 s
at rest, although the exporter is freed. From its source,
the likely cause is the allocator of wgpu (`gpu-allocator`): it takes memory to read
from the card in blocks and always keeps the last one, for the next time. This was read,
not tried without it.

**Curves.** Vello cut curves in lines up to 0.25 pixels away from them; with the
copies in `vendor/` it is 0.05. Against the exact circle, the edge is wrong by
5 to 7 levels of 255 on average instead of 29 to 35. When its buffers are full
Vello draws nothing, and finer curves fill them sooner, so they double for scenes with
many segments. Letters in view at once in the last scene that was drawn:

| Text | Before | Only finer | Finer, larger buffers |
| --- | --- | --- | --- |
| 9 px | 55,000 | 40,000 | 80,000 |
| 24 px | 45,000 | under 40,000 | 60,000 |

Beyond that a page still comes out blank.

`--benchmark` with 10,000 layers and 200 frames, the version before and this one,
two runs each, median and p99 in ms:

| View | Before | Now |
| --- | --- | --- |
| Everything | 19.83, 27.31 and 21.30, 42.28 | 20.56, 27.06 and 22.43, 35.23 |
| 50 % | 7.01, 6.77 and 7.92, 8.64 | 7.03, 6.86 and 8.20, 8.66 |
| 100 % | 7.00, 6.96 and 8.18, 8.99 | 7.02, 6.92 and 8.48, 8.83 |
| 400 % | 7.01, 7.02 and 8.06, 8.54 | 6.93, 6.97 and 8.81, 8.56 |

Six more runs of everything in view: the three at full speed of the version before
took 19.79 to 20.00 ms and the two of this one 20.01 and 20.13; the slow ones 26.74 to
27.07 and 26.92 to 27.65. It costs 0.2 to 0.4 ms there, and nothing seen closer.

`scripts\verify.ps1 -Gpu`: exit 0, 604 passed, 0 failed, 14 ignored.

## 2026-12-23: fonts seen in the picker and added on import

By Claude, on `claude/font-preview`. Tried in the app of the release profile, own
engine, with a data folder for tests:

- the picker shows installed names with their fonts at once, and Wingdings and its
  kind with the usual one; the 20 catalog names in view came within 6 s of the first
  opening, in fonts with only those letters for Google. 652 MB before, 680 after;
- a JSON with six families, five not installed: Inter, Lobster, Roboto Variable (as
  Roboto) and Metropolis were embedded 7.5 s after opening it, with their weights; SF
  Pro Display is in no catalog, is named at the top and drawn with another font. The
  `.dsg` takes 5 MB;
- the same file imported through the pipe.

With the GPUI engine catalog names keep the usual font.

`verify.ps1 -Gpu` with both engines: 607 passed, 0 failed, 14 ignored.

## 2026-12-23: a new import window

By Claude, on `claude/import-window`, from the approved proposal
`propuestas/importar.dsg`. Tried in the app of the release profile, own engine, with a
data folder for tests:

- a JSON of four pages and four families: the window shows it within 0.7 s of choosing it,
  Bricolage Grotesque, Onest and Yellowtail arrive and change the drawing and their own
  names, and SF Pro Display, in no catalog, is given another font from the list;
- four turned layers and one with interactions are told in two groups; pointing at a
  group marks its layers, and dots say which other pages have some;
- Enter and the button open it in a tab with its name, with the font that was chosen.
  From the notice it can still be changed, as one step to undo;
- a damaged `.fig` says why and what to do, and the zone takes another file;
- four real `.fig` files, only read: 40, 121, 436 and 3,328 layers, all their fonts
  found within 6 s; the largest was ready in less than 1.5 s;
- light and dark themes.

Found and fixed there: Enter did nothing, imported JSON lost its name, the
reason of a damaged file was not a sentence, and undo left the old font in the notice.

Not tried by hand: dropping a file from the Explorer (the function that chooses which
files are taken has a test) and the flight of the window to its tab, which is too
short for the screenshots.

Final check: `verify.ps1 -Gpu` with both engines, 614 passed, 0 failed, 14 ignored.

## 2026-12-23: the design area, and animations that can be exported

By Claude, on `claude/design-area`, from the approved pages of
`propuestas/zona-de-disenar-3.dsg`: eight more themes, the button that keeps proportions,
saved gradients and presets (schema 10), floating panels by mode that dock in the
properties, the quick wheel with its editor, the clear and focus arrangements, the bar
beside the selection, and animations as MP4, GIF, APNG and PNG frames. Tried in the app,
own engine, with a data folder for tests:

- the three arrangements in the three modes, in light and dark, and the window at 760 px;
  the arrangement is kept after closing and opening;
- the bar: durations, curves, what starts an interaction and its preview;
- the four formats, a part of the time, one layer, 1080 and 4K. Read back: GIF of 50
  frames, APNG of 120 with transparency, 91 numbered PNGs, and the MP4 decoded by Windows.
  The size told before was 98 KB for a file of 91, 56 for 57 and 720 for 840;
- an export stopped in the middle leaves nothing in the folder.

Found and fixed there: editing the base, the time label said 2000 at the place of 0;
dark texts could not be read in the miniatures of focus; its notes went under the
properties; and a curve had two names. The arrangements were not told to screen readers.

`--benchmark` with 10,000 layers and 200 frames, one run each, the version before and this
one, median and p99 in ms: everything 19.91, 21.33 and 20.48, 21.93; 50 % 7.02, 8.11 and
7.04, 7.83; 100 % 7.01, 7.90 and 7.03, 7.98; 400 % 7.01, 8.27 and 6.93, 8.56.

Memory with the sample open: 170 MB in use and 660 private before, 169 and 658 now; 188
and 673 in focus. Exporting MP4 in 4K (2778 x 2160) reached 1,448 MB in use and stayed at
345. The Windows encoder by itself takes about 1,050 MB at that size, the same with 40,
120 or 240 frames.

Not tried by hand: the wheel after restarting, own curves, the panels of images and styles
with real content, the history with many steps, and a screen reader. The buttons of the
wheel and of the bar are not in the accessibility tree; what they do is, elsewhere.

`verify.ps1 -Gpu` with both engines: exit 0, 683 passed, 0 failed, 16 ignored (the
ignored ones run apart with the card). The run before it hung: six tests opened the card
at once and the NVIDIA driver locked up, seen in the stacks. They now go one at a time.
The application opens it with Direct3D only and was not affected.

## 2026-12-23: what did not match the drawings of the design area

By Claude, on `claude/design-area`, after Juan compared the app with the approved pages:

- the lists of pages and of layers have rounded rows apart from each other and no lines;
  «Páginas» only has the button that adds one (deleting is in the menu of each page), and
  the commands of «Capas» that need a layer are shown when there is one selected;
- the clear arrangement opens a panel with all the pages: miniatures, a search, Enter for
  the first one found, Esc or a click outside to close. The strip follows the page shown,
  turns with the wheel, and fades and marks where it is when the pages do not fit;
- focus has a button beside the path that opens the same panel. It had no way to change
  page;
- a color or a preset dropped on one of several selected layers, or inside one of them,
  changes all of them, in one step to undo. What goes with the pointer tells how many.

Tried in the app, own engine, with copies: 24 pages, light and dark; choosing, searching
and naming a page, and moving one by dragging it; a color on three layers seen before
dropping it and undone with one Ctrl+Z, and a preset on the same three.

The strip turns with the wheel. A narrow window keeps its list of pages, and naming one
there does not open the panel (changed after seeing it could; not tried again by hand).

Not tried by hand: more than 30 pages (six columns), a gradient dropped on several
layers, and a drop inside a selected frame. The columns, the search and which layers change have tests. The pages of
the panel are not in the accessibility tree.

`verify.ps1 -Gpu` with both engines: exit 0, 689 passed, 0 failed, 16 ignored.

## 2026-12-23: a report when it closes because of an error

By Claude, on `claude/design-area`. Juan's window closed by itself while an animation
played and nothing said why. Each instance now keeps the last things it did in
`<data>/errors`; an error adds its message, file, line and stack; and the next start tells
of it, with a button that opens the report. Nothing is sent anywhere. The last 20 are kept,
without names of documents (an error of its own may name a file).

Tried in the app, own engine: an error put on purpose in the play button, only in a test
build, closed it with code 101, and Windows recorded nothing, as in Juan's case. Its
report had the line of the code and «Animate, playing». A forced end is told as «did not
close properly»; a normal close leaves nothing. The cause of Juan's close is still unknown.

«Color del lienzo» is also in the menu of the empty canvas. In focus it did not open the
properties, and in clear its panel could not be closed: Esc and a press on the canvas do.

Playing two animations for one or two minutes, memory grew 10 to 15 MB a minute (from 696
to 720 and from 715 to 741 private). It levels off: see the next
entry.

Not tried by hand: the button that opens the report, and an instance that was running
when the computer went off (it has a test).

`verify.ps1 -Gpu` with both engines: exit 0, 693 passed, 0 failed, 16 ignored.

## 2026-12-23: the memory while an animation plays does not leak

By Claude, release build, own engine, windows off the screen, two animations playing in a
loop for 12 minutes. Private memory in MB, at the start, 4, 8 and 12 minutes: 672, 709, 721
and 723; 702, 728, 742 and 742. It drops by itself several times, and the last 5 minutes
added 2 at most. The same page without playing stayed at 690. What grows was not
identified; no code was changed.

Nothing made it jump either: zoom up to 4,392 % and down to 5 % while playing, and eight
changes of size up to 3840 x 2100 (787 at most, 755 back at 1440 x 900).

The warning of Windows (RADAR_PRE_LEAK_64) near the time Juan's window closed says little:
in two days it named Explorer, rustdoc and rust-analyzer too. The cause is still unknown.

## 2026-12-23: a page as a PDF

By Claude, from the approved drawing (`propuestas/exportar-pdf.dsg`). `krilla` 0.8.2 writes
the file; `hayro` 0.10.0 reads it back, only in the tests.

- A test draws the PDF with `hayro` and compares it with the canvas in squares of 8 x 8,
  with texts as letters and as outlines: 14 levels of difference at most.
- A page with six frames and two loose layers, exported from the window (release, own
  engine, windows off the screen): six sheets with the sizes of the frames, in the order
  they were dragged to, without the one left out and with the loose ones last. Drawn by
  Windows (`Windows.Data.Pdf`) it looks right, variable fonts too, and `pdftotext` finds
  its texts. With outlines it finds none.
- By MCP: the six sheets, everything in one, and with outlines.
- Twenty frames: the strip turns, all of them are seen at once. Cancelled half way there is
  no file. With layers selected each is a sheet; dark and light.

Found while trying it, and corrected: the marks of a saved file stayed on another page, a
cancel near the end came after the file was written, and the layers inside of a chosen
frame had their own sheets.

A sheet held at the edge of the strip turns it, from the first place to the 20th, and
sheets move in the view of all of them too.

Not tried: Acrobat, printing, the GPUI engine by hand and a screen reader.

`verify.ps1 -Gpu` with both engines: exit 0, 711 passed, 0 failed, 17 ignored.

## 2026-12-23: GPUI is out of the project

Decided by Juan, made by Claude. Removed: `vendor/gpui` and its patch, the bridge of
textures between Direct3D 12 and 11 with its probe and tests, the choice of engine when
building, and the probe with GPUI. The code names `designer_ui` directly. `Cargo.lock`
goes from 825 packages to 489. Two windows, one of a version before this and one after,
no longer pass layers through the clipboard to each other: the names of its formats changed.

Tried by hand in a release build: drawing, moving, copying and pasting a layer, the three
modes, the bar of a text and the export window. No error was reported. Juan tried the
build before this one, with the PDF.

`verify.ps1 -Gpu`, now with one engine: exit 0, 506 passed, 0 failed, 14 ignored. There are
fewer because those of the application ran twice, and those of the bridge are gone.

## 2026-12-23: layers that turn

By Claude. A layer has an angle around the center of its bounds (`designer_core::turn`).
It is saved only when it is not 0, so files without turned layers do not change.

- Tests: places inside turned frames, moving, resizing, grouping, auto layout, keys, states
  and components in the core; an export of a frame at 90 degrees compared with its picture
  turned, and a PDF read back; import with and without `size`; several layers turned and back.
- By hand in a release build, with simulated input in a window off the screen: turning a
  frame with the dial, moving and resizing inside it and the frame itself, writing and
  selecting in a turned text, moving an anchor of a turned path, two layers at once,
  undo, two full turns in the timeline and the miniature of the start window.
- Four real `.fig` files imported by MCP with the version before and this one. In one, six
  vectors that turn 90 and 180 degrees give the same pixels as before, when they were
  outlines. In another, 17 warnings of rotation are gone and only the turned layers change.
  In a third, 13 warnings are 9, all of mirrored layers.

Not tried: the cursor for turning on the screen (it was only drawn apart and its test
passes), a prototype whose states turn a layer by hand, and the angle in a Figma JSON
without `relativeTransform`, whose direction comes from what is known of the API.

`verify.ps1 -Gpu`: exit 0, 530 passed, 0 failed, 16 ignored.

## 2026-12-23: panels and tree, step 1: search and filters

By Claude, from page 2 of `propuestas/paneles-y-arbol.dsg`, which has no animation to play.
Sizes read from the drawing by MCP; its panels are drawn at 1.45.

- Tests: names in any case, with and without accents, with the accent as a character of its
  own, Vietnamese and Korean; the flat list, filter and search together, folded layers; the
  field, the filters and the list for a screen reader.
- By hand, simulated input in windows off the screen, dark and light, Spanish and English,
  at hand and clear: typing, Enter, Down to the results, Esc once to empty and again to
  leave, the cross, a filter on and off, no results, dragging a row while filtered (it
  chooses several and moves nothing), and folds and scroll as they were afterwards.
- Choosing a result selects it on the canvas and leaves the search. Deleting it and undoing
  update the list.
- 10,000 layers, release, 300 frames, RTX 4050 Laptop: mean interval 20.3 ms before, 20.3 ms
  now and 20.6 ms with a letter searched. What was found is kept until the page or the
  search change; without that it was 22.2 ms. The frame of a new letter takes about 47 ms,
  26 of them to build the tree of the screen reader again.

Differences with the drawing:

- The button of the color marks is not there: it is step 2. The tabs are step 4; until then
  the heading keeps its name and the buttons to group, raise and lower.
- The panel is 248 px wide (`LAYERS_WIDTH`), drawn 270. The indent is 14 px, drawn 16. The
  text is 13 px, drawn 12.8. The border of the field while typing is 2 px, drawn 1.5.
- The button that folds everything is dimmed while something is searched: a flat list has
  no folds. The drawing leaves it as always.
- The rows keep the eye and the lock, which are not drawn.

Component sets count as components, as their icon says. A layer that is a component is not
under frames.

Not tried: a real screen reader, the filters in a narrow window, and motion turned off (there
is no new motion).

`verify.ps1 -Gpu`: exit 0, 533 passed, 0 failed, 16 ignored.

## 2026-12-23: panels and tree, step 2: color marks

By Claude, from page 2 of the drawing, second screen (sizes by MCP). `Node.mark`, schema 12.

- Tests: the mark in one layer and not in what it holds, taken out, in a locked layer, in
  copies, and in instances (their own, kept when the main component changes); saved and
  read; a file of schema 11 without marks; the filter.
- By hand, simulated input in windows off the screen, dark and light, Spanish and English:
  one layer and four at once, one undo for the four, changing the color, the filter, the
  duplicate, dragging a marked layer, save and read again by MCP. A page draws the same
  bytes before and after marking.
- Twelve files saved by other builds, of schemas 7, 8, 9 and 10, open. Those of 1 to 6 are
  only in tests with made-up documents: real ones come with the guarantee of the alpha.
- 10,000 layers, release, five runs of each: mean interval 20.1 to 20.6 ms before (20.3 on
  average) and 20.3 to 21.0 ms now (20.7). The ranges overlap and nothing that draws the
  canvas changed, but the difference of 0.4 ms is not explained. The panels take the same,
  0.5 ms.

Found with it, and corrected in the engine: while a key was being answered nobody could
ask whether the focus was inside something (`contains_focused` was always false), so the
Tab key did not stay inside the windows over the workspace. It has a test. The menu now
takes the keyboard: before, the arrows moved the tree behind it.

Differences with the drawing:

- The colors are the first thing of the menu that a layer already had, as wide as it is,
  not a card of their own. «Quitar» is there only when some selected layer has a mark.
- The same menu opens from the canvas, so the colors are there too.
- The layer being dragged has its icon, its bold name and the accent border, as drawn, but
  it is as wide as its name, and the row stays in its place until it is dropped.

Not tried: a real screen reader, which is told the name of the color.

`verify.ps1 -Gpu`: exit 0, 539 passed, 0 failed, 16 ignored.

## 2026-12-23: panels and tree, step 3: one base for every panel

By Claude. Nothing new to see. `designer-engine/src/arrangement.rs` says where every panel
is, in each of the nine pairs of interface and mode: groups with tabs at the left, right and
bottom, stacks that float, what is docked in the properties, and what was closed. Pages,
Layers, Properties, Timeline, States and Interactions are kinds of `PanelKind`.

- Preferences written before are read into the nine. A repeated panel stays where it is found
  first, a missing one goes back to its usual place, and an arrangement that cannot be read is
  the usual one without losing the rest of the preferences.
- The nine combinations, with old preferences that have five floating panels, three docked,
  one of them folded, and the four sizes changed, against the build of step 2 at 1440 x 900:
  six are equal in every byte and three differ in one or two pixels, by 1 of 255.
- By hand, simulated input: the layers made wider, a panel carried to the properties, another
  one moved over the canvas; the file has it, and only for that interface and mode.
- What changes for the person, as the guide says: what is opened, moved or resized in one
  interface and mode stays there. Before it was the same in all of them.
- Decided here, because the guide does not say it: what is docked among the sections of the
  properties is kept as it was.

`verify.ps1 -Gpu`: exit 0, 546 passed, 0 failed, 16 ignored.

## 2026-12-23: panels and tree, step 4: at hand

By Claude, from pages 1, 3, 6 and 7 of the drawing (page 1 is drawn at its size, so the
measures are those). `shell/sides.rs` places the groups and the edges; `shell/pieces.rs`
carries them.

- Tests: how the room is shared, that nothing is under its least height or over the canvas,
  empty sides, where each point of the window lands, floating sizes, and that the content
  follows the middle of the canvas. The tabs for a screen reader.
- By hand, simulated input in windows off the screen, dark and light, Spanish and English,
  in the three modes. The animations of pages 3, 6 and 7: layers under and over the
  properties, joined in tabs, pages after them so the left side disappears, back to the
  empty side, floating and resized by its corner, the timeline higher, the curves beside
  it and under the properties, the states and the layers in tabs, the live view floating.
  Escape while carrying puts it back. The menu of the tab, also with Shift+F10 and arrows.
  Closed from the tab and opened again from the menu of panels.
- 760 px wide it keeps its own layout, and what was saved is the same afterwards.
- Clear and focus against step 3: only the headings of the floating tools change, and the
  curve, which the timeline leaves to its panel while it is open.
- 10,000 layers, release, 300 frames, three runs of each, one after the other: mean interval
  27.9 to 33.6 ms before and 29.8 to 32.2 now, 30.7 on average both. The computer was
  busier than in the steps before, where it was 20 ms, so only the comparison counts.

Seen twice and not explained: the carried panel landed alone, where it was, in the
simulated tests. It was not seen again in nine runs with traces. A panel only lands when
Windows says that the button was released, and the test had not said it there. A real click
elsewhere while the window has the pointer would do it, but it was not proved.

Differences with the drawing:

- The heading of the layers keeps its buttons to group, raise and lower, and the tools
  keep their cross. The drawing has neither.
- The name of the place where it lands goes over the carried panel, which could hide it.
- The size is told beside the edge too when it is between groups, or of a corner.
- The curves tab has the curve and the saved ones. The drawing shows only its name.

Decided here, because neither says it, to be asked to the owner:

- Animating at hand, the pages start closed, as drawn. They open from the menu of panels.
- What was docked among the sections of the properties stays so, but at hand nothing new
  is docked that way: it lands over, under or in tabs.
- In a narrow window the edges are not dragged, so as not to change what is saved.

Not tried: a real screen reader, a real mouse, and a second screen of another scale.

`verify.ps1 -Gpu`: exit 0, 554 passed, 0 failed, 16 ignored.

## 2026-12-23: panels and tree, step 5: saved arrangements

By Claude, from the screen `Guardar disposiciones` of page 1, drawn at its size, and the
end of page 3. `shell/arrangements_view.rs`; what is kept is in the preferences
(`kept_arrangements`), up to 24.

- Tests: everything at the right in the three modes, one kept designing used in the other
  two, when two arrangements are the same, names that are not repeated, a damaged entry that
  does not lose the others, and small drawings that stay inside and show each group.
- By hand, simulated input, dark and light, Spanish and English, at hand, clear and in a
  window 700 px wide: a layout changed by hand, kept, with another name, chosen again from
  another mode, deleted; at the right; back to the original and undone; and everything still
  there after closing and opening.

Differences with the drawing:

- The small drawings come from the real arrangements, so the pages are lower than drawn.
- The two buttons are dimmed when they would do nothing: the current one is already kept, or
  it is the original.

Decided here, to be asked to the owner:

- Choosing «A mano», «Despejado» or «Foco» gives its original panels, also if they had been
  changed, because the guide says that choosing changes the arrangement and that one press
  gives back a tidy window. The notice to undo it comes out only when what was there is not
  one of the list. The cards of the settings change the interface and keep its panels.
- One kept in a mode has in another one what it needs there: states for pages,
  interactions for properties, and the timeline in its place.
- Which tab was shown does not count to say which arrangement is the current one.

Not tried: a real screen reader. The card has no nodes of its own in the accessibility tree,
nor had the one before; the same choice of interface has them in the settings.

`verify.ps1 -Gpu`: exit 0, 561 passed, 0 failed, 16 ignored.

## 2026-12-23: panels and tree, step 6: clear

By Claude, from page 4. In clear the layers, the pages and the properties are now the same
floating panels as the others (`shell/pieces.rs`), not cards of their own.

- Tests: how joined panels share the room, with one folded, and without room; a new panel
  opens beside those at the edges; and where a panel saved by an older version goes.
- By hand, simulated input: page 4 whole, in its order (the layers shortened by the corner,
  the properties under them with the place lit and its name, the design going to the middle,
  each one folded and unfolded). Also: both carried by the first heading, one separated by
  its tab, joined in tabs, the menu of the tab, closed and opened from the menu of panels, a
  tool docked in the properties, the width by the side, 1000 and 860 px wide and back, the
  three modes, dark and light, Spanish and English.

Differences with the drawing:

- An unfolded panel is as tall as what it has inside, if there is room, and not more: the
  last one does not leave an empty part under it.
- The corner is in every unfolded panel, not only in the one that is about to be resized.

Decided here:

- The bar of tools, the zoom and the design are centered in what the panels at the edges
  leave. One left in the middle of the canvas covers what is under it, as the tools did.
- The properties alone, with nothing selected, stay hidden, as before.
- The timeline stays at the bottom, as before, without a tab: page 4 only draws the design
  mode.

Benchmark of 10,000 layers, step 4 and now, twice each: 20.7 and 21.4 ms before, 20.8 and
20.9 ms now, on average.

`verify.ps1 -Gpu`: exit 0, 563 passed, 0 failed, 16 ignored.

## 2026-12-23: panels and tree, step 7: focus

By Claude, from page 5; the height of the tree (376 with its heading) is that of the drawing.

- The tree and the properties of focus are the same floating panels as in clear, each with
  its button. The stage of the canvas, the bar, the zoom, the strip of pieces and the notes
  use only what the panels at the edges leave (`side_insets`).
- Tests: the notes stay between the panels and never on the piece, at both sides. The code
  of the edges that no longer exist is gone from `shell/panels.rs`, with its test; how the
  panels give way in a small window is tested with the joined ones.
- By hand, simulated input: page 5 whole, in its order (going to a piece, the tree, another
  piece from it, the properties, under the tree with the place lit, `Esc`), 1440 x 900 and
  1000 x 700 with both panels, the three modes, dark and light, Spanish and English. Nothing
  covered another at either size. Clear and at hand looked at again.

Differences with the drawing:

- The properties keep the miniature and the rows of what the piece has inside, that focus
  already had. The drawing shows only the plain properties.
- Joined panels are 8 apart, as the guide says; the drawing leaves 16.
- The bar of tools goes to the middle of the room with the piece, as in clear. In the drawing
  it stays in the middle of the window.

Decided here:

- With less than 480 px between the panels there are no notes, and the piece takes their
  room. The zoom goes over the piece when it does not fit beside the bar.
- When the timeline does not fit between the panels, they end over it.
- Which panels are open in focus is kept, as in the other two, for each mode.
- A note under a panel left in the middle of the canvas is not shown.

Benchmark of 10,000 layers, step 6 and now, five runs each in turns: 21.4 ms on average
before (20.9 to 22.4) and 22.1 now (20.8 to 23.2). The difference is smaller than that
between runs of the same program, and what is measured, the panels at hand, did not change.

`verify.ps1 -Gpu`: exit 0, 562 passed, 0 failed, 16 ignored.

## 2026-12-23: files of every version

By Claude. `crates/designer-engine/tests/old_files.rs` and `tests/files/v01.dsg` to `v12.dsg`.

- Versions 1 to 11 were written by the code of their time: the last commit with each version
  of the format (b0cf3f6, 3b76b5c, f9ab639, 5d1b53b, 45421d7, 4d329c6, 003f0b6, d901da9,
  c49f3c7, 5a11e92, 6dacda0), its `designer-core` and `designer-engine` built apart. Each one
  read the same document, without what it did not know yet, and saved it with its own writer.
- They are made for this, not documents someone worked on: they have every kind of layer and
  every property that each version could save, which a real one would not.
- The tests: every one opens, no value that was in the file is lost or changed, and it is
  saved again as one of today. The document of version 12 is written field by field, so a new
  field does not compile until it is there, and the names in the file must not change.
- Tried by renaming a field by hand: both tests fail and say which one is lost. Put back.

What it does not prove: that every old document looks the same, only that its data are all
there. There is no picture of how each version drew them.

`verify.ps1`: exit 0, 549 passed, 0 failed, 17 ignored.

## 2026-12-23: what the owner found trying the panels

By Claude. The owner tried the seven steps of the panels and sent 22 notes. These are the
ones that were faults or small changes; the brush, the grid, changes by resolution and a
library of interactions wait for after the alpha.

- **Drags over floating panels.** The root of the window followed them only while nothing
  covered it, and a floating panel covers it. So in clear the marker of the timeline and the
  numbers of the properties did not move. `on_any_mouse_move` of `designer-ui` hears them
  always. The new test names both cases.
- **Animate.** Moving the marker turned on a mode in which the canvas refused every press.
  The mode and its button are gone. `stage.rs` turns what is done on the moment shown into
  keys for what is animated, in the sequence whose track is seen, and changes of the design
  for the rest. An animated shape between two keys says that it needs one.
- **Prototype.** The canvas works like in the other modes, on the state shown, and `testing`
  is the mode in which it answers as the design would. Decided by the owner. Decided here:
  the initial state changes the design itself, unless the file already has changes in that
  state, because the other states start from the design.
- **New states** no longer change the color by themselves.
- **Zoom.** 0.1% to 25600%, as `document.rs` had a second limit. At 25600% a curved edge at
  about 1,100 units from the origin was sharp and moved evenly. It was not tried much further
  from the origin, where 24 bits place things worse.
- The rest: the pen, the lines, the map, the notices, the curves, the numbers and Ctrl+F4.

Tried in the real program, by messages to its window: clear in Spanish and dark, at hand in
Spanish and dark, focus in English and light. The marker, keys made by moving a layer, numbers
dragged and typed, the curves out and back in clear and at hand, a hover on one layer that
moves another, Escape out of the trial, a path closed with a curve, a line picked beside it,
the map wider and taller, the zoom moved and back to its corner, both ends of the zoom, a
notice that left, and Ctrl+F4 with unsaved changes. Not tried: a screen reader with the new
buttons, and nested sequences by hand, which only a test covers.

Benchmark of 10,000 layers, step 7 and now, three runs each in turns: 20.6 ms on average
before and 20.7 now. The same.

`verify.ps1 -Gpu`: exit 0, 571 passed, 0 failed, 17 ignored. Before that it failed once, in
the test that fixed the old limits of the zoom, which now has the new ones.

## 2026-12-24: the second trial of the owner

By Claude. Six more notes; five are done, and the one about a prototype that is always live
is below.

- **Curves.** Beside the timeline they had no tab, so nothing to drag. They have it now.
- **Space.** The focused button took it. In animate it is a command that comes first, and it
  plays on release, as holding it moves the canvas. Texts and menus keep theirs.
- **Handles.** The line of a handle could not be picked. The closest point wins, so a short
  handle is not hidden by its anchor, and what is picked does not jump to the pointer.
- **Zoom.** `step_aside` finds the shortest way out. Loose panels are moved, and the tool bar
  only while the zoom is there. The zoom goes out of layers, properties and timeline.
- **Files.** Windows gives the path alone and `parse_options` refused it.

Tried in the real program, clear, dark, in Spanish: the curves out, space with the focus on
an alignment button, the zoom left on the tool bar, on the layers and on the curves, and a
handle dragged by the middle of its line. At hand, the curves out. A file opened by its path
alone with the release build. Focus was not tried again.

`verify.ps1`: exit 0, 559 passed, 0 failed, 17 ignored, without the tests of `-Gpu`: the
renderer did not change.

### The canvas of the prototypes, always live

By Claude. The owner asked to take away the button that tried the prototype. `testing` is gone.
`live_canvas.rs` keeps a second `PrototypePreview` with what the pointer brings, only to be
shown. The state chosen in the panels is still the one edited, so a drag that begins over a
hovered button changes the design and not its hover. Other states hold still.

- A press is a drag after 3 pixels, and what the pointer brought goes away then.
- Over a handle nothing hovers, and handles are hidden while another state is seen, as they
  are where the chosen one has them.
- A click over a layer in its hover state did nothing if it was defined from the state before.
  It works now, in the live panel too, with a test.

Tried in the real program, clear, dark, in Spanish: a hover on one layer that moves another,
with that one selected, a click with a hover on the same layer, Escape, and a drag that began
over the hover. The click outside was done, but nothing on screen told both states apart.
Not tried: nested frames, a prototype with many layers, at hand and focus.

`verify.ps1`: exit 0, 560 passed, 0 failed, without the tests of `-Gpu`.

### What was left to try by hand before the alpha

By Claude, in the real program. No fault: a text and a path edited while animating, keys of a
shape and the notice between two of them, a layer moved from the main animation that is keyed
in the sequence seen, the button that closes a notice, the live prototype at hand and in
focus, the zoom kept after closing and opening, and a window of 900 by 640 in the three
arrangements. Faults found and fixed:

- In focus a new state left the person in it with no way back in sight. The path has it now.
- States opened with the layers closed went to a side that clear and focus do not have, and
  were lost. `Arrangement::put` uses the place of the closed one, and joins what is there.
- The notes of focus pointed at the place of the design, not of the state or the moment.
- An empty sequence said that the document had no animations.
- In a narrow window the button that folds the tree was cut.
- `scripts/verify.ps1`: exit 0, 561 passed, 0 failed, 17 ignored (hardware tests not repeated;
  the renderer did not change).

### What the owner missed in the last trial

The owner tried everything and approved it except for these points. By Claude: format, core,
interface and tests.

- Keys for the fill, the stroke, the corners and the effects (`PaintTrack`, `Property::Radius`),
  routes with bends (`Route`, `legs`) and states that change all of that (`NodeOverride`).
  Schema 13, with its kept file `v13.dsg`; those of before are the same.
- Pictures of the clipboard and copied image files.
- Two faults of focus seen in a video of the owner. The note of a layer changed sides during
  the zoom, as its point is exactly in the middle and the numbers of the zoom are not exact:
  the side is chosen now with the place in the page. The zoom went to the place of the design
  and not to that of the moment.

Tried in the real program with simulated input: a line bent by its middle, a place moved,
undo, the layer that faces its route, a color and a shadow between two keys, a gradient, a
stroke, corners and a shadow in a state of the prototype, a picture copied in a browser, and
20 frames in a row of the zoom of focus with the note always at the right. Not tried by hand:
files copied in the explorer, a route inside a turned frame or in a nested sequence, and the
export of a film with them (it draws the same pages).

- `scripts/verify.ps1`: exit 0, 573 passed, 0 failed, 17 ignored. Those of the hardware, as the
  drawing over the canvas changed: 15 passed on an RTX 4050, and `gpu_probe`. A first run
  failed when the computer ran out of memory while linking; with three jobs at once it passed.

### After the owner tried that version

Found by the owner with a picture and a video, reproduced and corrected by Claude:

- In focus the timeline was drawn over the list of panels and the panels. It goes under them now,
  in clear too, and a new panel looks for a place out of it.
- The curves let go over the timeline of focus went back to it, where they are under all the
  tracks and nobody sees them. They only go back to a timeline that has them at a side.
- The panel of the curves had a gap inside the properties, as a row that wraps is measured
  wrong, and it went over the timeline when it floated, as it was placed with a height of up to
  480 and drawn with more.
- What is pasted goes where the pointer is, and not in a chosen frame that would cut it.

Tried in the real program: the list and the curves in focus, the curves docked and floating in
clear, and Paste of the menu of the canvas. Ctrl+V uses the same place, but the simulated input
cannot keep the pointer over a window that is out of the screen, so that was not seen.

- `scripts/verify.ps1`: exit 0, 574 passed, 0 failed, 17 ignored (the renderer did not change).

The owner said that clear was still wrong. There the properties, that are shown while a panel is
carried, left when it was let go with nothing selected, and the guide was as tall as what is
carried and not as the panel. Both corrected and tried in the real program with the same steps.

- `scripts/verify.ps1`: exit 0, 574 passed, 0 failed, 17 ignored.
