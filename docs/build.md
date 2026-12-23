# Building Designer

## Windows prerequisites

- Windows x64 and a compute-capable GPU for the graphics probe.
- Visual Studio 2022 Build Tools: Desktop development with C++, MSVC and Windows SDK.
- Rust MSVC toolchain, including `rustfmt` and `clippy`.
- Git and enough disk space for Rust, SDKs and GPU dependencies.

After installing the prerequisites, open a fresh PowerShell terminal at the
repository root. Do not rely on a developer's absolute paths.

```powershell
rustup show
rustc --version
cargo --version
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-targets --all-features --locked
cargo test --workspace --doc --locked
$env:RUSTDOCFLAGS = '-D warnings'
cargo doc --workspace --no-deps --locked
```

`Cargo.lock` and `rust-toolchain.toml` are checked in and every command uses
`--locked`. There is no installer or file association yet; previews are zip files.

## Running the application shell

```powershell
cargo run --locked -p designer
```

Cargo never deletes what it built before, so `target` grows to tens of
gigabytes. To keep only the two release executables, close Designer and run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build.ps1
```

It builds them into `target\release` and, if that worked, deletes everything
else in `target` except `target\package`. The next build starts from nothing;
`-KeepCache` skips the cleaning while changing code.

The application opens the sample document. Ctrl+N creates an empty document;
Frame, Rectangle and Ellipse draw shapes by clicking or dragging, Pen draws
paths and Text writes on the canvas. A double click edits a path or a text and
Escape leaves it. Move selects
and drags layers. Delete removes an unlocked selection. The inspector edits names,
bounds, rectangle radius, opacity, fill, visibility, locking and frame clipping.
Enter or focus loss commits one undoable transaction; Escape restores the value.
Numbers accept a decimal comma or point, and fills accept `#RRGGBB` or
`#RRGGBBAA`. Invalid values revert with a Spanish status message. Layer controls
toggle visibility and locking, and raise/lower within the sibling paint order.
In Preview, bounds, fill and opacity edit the selected state's overrides;
reset controls restore inheritance from the base node. The canvas
appears a few seconds after the window, while its shaders are prepared.

Launch options set the initial state, mainly for screenshots:

| Option | Meaning |
| --- | --- |
| `--size 1440x900` | Window size in logical pixels, at least 390x560. |
| `--screen NAME` | A mode (`design`, `animate` or `preview`) or a window over it (`documents`, `import` or `settings`). |
| `--page N` | Zero-based page index. |
| `--select ID` | Node id to select on that page. |
| `--panel NAME` | `layers`, `canvas` or `inspector`; used below 840 logical pixels of width. |
| `--timeline` | Start in the animate mode, as `--screen animate`. |
| `--light` | Start with the light theme. |
| `--open FILE.dsg` | Open a local document instead of the sample. |

Keyboard: Tab and Shift+Tab move focus, Enter or Space activates the focused
control. Ctrl+S saves, Ctrl+Shift+S saves as, Ctrl+O opens, Ctrl+Z undoes,
Ctrl+Y or Ctrl+Shift+Z redoes, Escape cancels a drag. Ctrl+G groups the selected layers, Ctrl+Shift+G ungroups them. Ctrl+T switches between designing and animating and Ctrl+Shift+L switches theme.
Arrow Up/Down changes the active list selection, while Home/End jump to its
first/last item. This covers layers, recent documents, prototype states, and
timeline sequences/keyframes after selecting one of those timeline rows.
Left/Right moves between the top-level sections.

In the timeline, select a layer and property, seek to a time, then add or
adjust a keyframe. The curve button cycles through constant, linear, ease-in,
ease-out, and ease-in-out presets; the adjacent graph shows the curve, and its
handles and numeric fields edit it. Playback loops for the page duration. `Editar base` returns the canvas
to its unanimated values. Nested sequences can be added at the current playhead
and selected from the timeline. A child sequence uses an offset and duration
relative to its parent, plays once, then holds its last values. The
Shape channel sets morph keys between paths with matching segment topology;
edit the shape on the canvas at the playhead.

Application identity is centralized in `designer_engine::identity`: display
name, storage directory, named pipe prefix and recovery directory name.
`data_dir()` resolves `DESIGNER_DATA_DIR` first, then `%APPDATA%/Designer`,
falling back to the temporary directory plus `Designer`. Empty environment
values are treated as absent. The app stores preferences under
`<data_dir>/preferences.json` and keeps unsaved-session snapshots under
`<data_dir>/recovery/`. Dirty documents are snapshotted at most once every
30 seconds; abandoned snapshots are offered at startup for recovery or explicit
discard. Invalid snapshots are reported and retained unless explicitly
discarded.

The Preferences section shows the active local session pipe and the
`designer-mcp --connect` and `designer-mcp --open <file.dsg>` command forms.

New frames drawn with the frame tool clip descendants. Figma JSON imports
honor `clipsContent`; legacy documents remain unclipped unless explicitly
changed. The renderer uses ancestor Vello clips and excludes clipped-away
descendants from hit testing. The transform API includes bounded pointer-anchor
zoom math, and the shell exposes interactive zoom and pan controls.

`text_field::EditState` provides window-independent single-line editing with
UTF-16 platform ranges and composition replacement. Tests cover Spanish dead-key
composition, supplementary Unicode characters, selection, deletion and reversible
commits. A reusable GPUI field now registers an `EntityInputHandler`, paints
selection and caret, and supports keyboard navigation and clipboard operations.
AccessKit text controls expose SetValue using the same commit path as Enter.
Manual IME, screen-reader, theme and responsive-layout validation remains for
the graphical reviewer; automated verification does not launch a window.

## Interface engine

`crates/designer-ui` draws the interface: windows and input with winit, layout
with Taffy, text with Parley and everything on the GPU with Vello and wgpu. It
offers the part of GPUI's interface that the application uses, under the name
`gpui`, so the panels are the same files with either. What differs is in
`crates/designer/src/engine/`. GPUI can still be chosen:

```powershell
cargo build --release -p designer --no-default-features --features gpui-engine
```

It uses Direct3D 12 if `dxcompiler.dll` is beside the executable, then Vulkan,
then Direct3D 12 with the older compiler, which starts much slower. Without a
graphics card Windows draws with the processor; it works, but it is slow. If the
graphics device is lost the window makes another and goes on.

## Troubleshooting

- `link.exe` missing: install the C++ workload, not only the Visual Studio installer.
- `cargo` missing: reopen the terminal after rustup installation.
- Package downloads fail: check network/proxy access to crates.io and static.rust-lang.org.
- GPU unavailable: record the adapter and driver; do not claim a GPU test passed.

GPU validation must run on real hardware. Unit tests alone cannot establish
composition correctness, accessibility, or frame pacing.

## Feasibility probes

```powershell
cargo run --locked -p designer-render --example gpu_probe
cargo run --locked -p designer-render --example gpui_probe
cargo run --locked -p designer-gpu-bridge --example composited_probe
```

The first probe submits 120 offscreen Vello frames on a hardware DX12 adapter.
The second opens a plain GPUI window. The third composites animated Vello
content inside a GPUI window through shared GPU textures; pass
`-- --frames 600` to close automatically and print pacing figures for the probe
scene, or `-- --translucent` for the alpha-blending check. None of them is the project benchmark ([benchmark](benchmark.md)). See
[GPU interop](gpu-interop.md) for what the integrated probe does and does not
validate.

Run the complete checks with `./scripts/verify.ps1`. Add `-Gpu` only on a machine
with the required hardware; it also runs the bridge contract tests and opens
the composited probe window briefly. The ordinary CI job does not run a GPU smoke test.
