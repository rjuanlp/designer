# Architecture

## Graphics gate (ADR-001)

The interface and the canvas are drawn by Vello in the same scene and on the same
device, by `designer-ui` ([interface engine](../docs/interface-engine.md)). A CPU-readback
image upload is not an accepted interactive rendering implementation.

Until 2026-12-23 the interface was GPUI, or could be: Vello shared Direct3D 12
textures with its Direct3D 11 renderer through NT handles and fences. That bridge, the
patch of GPUI and their measurements are in the history of Git, up to the commit
before the one that removed them.

DPI changes and hybrid-GPU machines are still unvalidated, so the gate stays open.

## Target process model (ADR-002)

`designer` is the window; `designer-engine` owns document state/history;
`designer-mcp` adapts rmcp stdio to the engine. Windows named pipes are restricted
to the current user. All clients address the same document instance.

Commands include document ID and expected revision. The engine validates a whole
transaction before committing, publishes deltas, and returns a revision plus
affected IDs. Conflicts never silently overwrite another client's work.
GUI animation evaluates immutable snapshots using the shared pure animation
library; playback does not create history entries. Queues are bounded.

## Current crates

- `designer-core`: typed document tree (pages, nodes, colors, validation) and
  the built-in sample document. No interface or GPU dependency.
- `designer-engine`: in-process document sessions, bounded transaction history and
  validated ZIP/JSON `.dsg` persistence. No UI or GPU dependency.
- `designer-render`: turns a page into a display list and a Vello scene. The
  display list is plain data and is tested without a GPU.
- `designer-ui`: the interface engine: windows, layout, text, input and drawing.
- `designer-gpu-bridge`: what is asked of Windows directly (video, clock, memory, typed
  characters), the only crate with `unsafe`.
- `designer`: the shell. Interface tokens live in `theme.rs`, every
  user-visible string in `strings.rs` (Spanish, one place to translate), the
  on-demand canvas renderer in `canvas.rs` and the views in `shell.rs`.

The shell renders the canvas only when the page, selection or size changes,
not on every frame. The GUI uses the in-process engine. Multi-client revision
checks, IPC, recovery and `designer-mcp` remain targets.

## Target module boundaries

Document, geometry/layout, commands/history, animation, persistence/import,
rendering, interface, IPC and MCP remain independent modules. The core does
not depend on the interface or GPU availability. Unsafe code is forbidden outside
`designer-gpu-bridge`, where every unsafe block must document its invariant.

## Delivery order

S00 graphics gate; S01/S02 shell; core vertical slice; S03; S04/S05; S06/S07;
performance, accessibility, packaging. Documentation follows implementation.
