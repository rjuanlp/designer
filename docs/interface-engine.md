# The interface engine

`crates/designer-ui` opens the windows, lays the interface out, draws it and
tells it what the user does. Until December 2026 the application could also be built
with GPUI, which this crate replaced.

## Where it joins the application

- The application uses `designer_ui::` everywhere.
- `crates/designer/src/engine.rs` gives the canvas the device of the window and puts
  its texture under the interface.
- Many names and signatures are those of GPUI, because the application was written
  for it. `designer-ui` has only what Designer uses; add what is missing.

## Its parts

| File | What it does | What it relies on |
| --- | --- | --- |
| `platform.rs` | The event loop, the windows and their events | winit, accesskit |
| `gpu.rs`, `compositor.rs` | The graphics card and what gets on screen | wgpu, Vello |
| `app.rs` | Entities, their observers, and work left for later | |
| `task.rs` | Work that waits, on this thread and on others | |
| `window.rs` | The state of a window and the building of a frame | |
| `window/layout.rs` | Room and place of each element | taffy |
| `window/paint.rs` | Rectangles, shadows, paths, clips and textures | Vello |
| `window/events.rs` | Who hears the pointer and the keys | |
| `window/focus.rs`, `window/input.rs` | Keyboard focus, writing and composing | |
| `window/access.rs` | The tree of assistive technology | accesskit |
| `text.rs` | Shaping, measuring and drawing text | parley, Vello |
| `div.rs`, `list.rs`, `image.rs`, `scroll.rs`, `overlay.rs` | The elements | |

What each library touches is short, which keeps it replaceable by itself:
parley is only in `text.rs`; winit in `platform.rs` and `gpu.rs`, besides the
cursors at the end of `div.rs` and the owner of a dialog in `app.rs`; the
layout is computed only in `window/layout.rs`, with the types of taffy in
`style.rs` and in the elements that scroll or float.

## How a frame is built

1. Something changes and calls `cx.notify()`. The windows whose last frame used
   that entity, and only those, need another one. A window notes what it uses
   while it builds the frame, so a view does not have to declare anything.
2. The whole tree of the window is built again: `request_layout`, `prepaint`
   (places, and who is under the pointer) and `paint`, into a Vello scene.
   Texts that were on screen are not shaped again.
3. The scene is drawn over the textures of the canvas, and shown with the next
   refresh of the screen. Waiting for it is what the thread does when frames
   come faster than the screen; `soak.ps1` shows it as answers of some
   milliseconds.

All windows share a device and a renderer. If the device is lost, each window
notices on its own and all end up on the same new one; the canvas begins again
when `Graphics` changes.

## Adding to it

- **An element:** implement `Element` for it (`canvas` in `div.rs` is the
  shortest) or, better, build it from `div()`. State that lasts goes in an
  entity, not in the element.
- **Something to paint:** a method in `window/paint.rs`. Places are in logical
  pixels; it has to respect `self.offset`, `self.opacity` and the clips.
- **An event of the system:** `Host::event` in `platform.rs` turns it into one
  of `events.rs`, and `Window` dispatches it.

`src/tests.rs` drives whole windows without a screen or a graphics card: a test
for any of these is a few lines there.

## How it is checked

`scripts/verify.ps1` for the code; `scripts/soak.ps1` uses the real application
for as long as wanted and reports errors, growth and answer times;
`scripts/check-close.ps1` closes it with unsaved changes; `--benchmark` gives
frame times.

Not tried by a person or on other equipment: screen readers, lists of
candidates for Chinese or Japanese, two screens with different scales, and
graphics cards other than that of the development computer.
