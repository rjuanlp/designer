# Changelog

## Unreleased

## 0.1.0-alpha.1 — 2026-12-24

The first alpha: for real work, and what it saves will open in every later version.

- Fills, gradients, strokes, corners, shadows and blurs have keys: each one changes with time
  like the position does. The diamond beside each property puts its key, and with keys any
  change goes to the moment you see.
- A layer can follow a route. With keys of X and Y, its way is drawn on the canvas: drag the
  point in the middle of a line to bend it, its handles to shape it and its places to move
  them. The layer can turn to where it goes.
- A state of a prototype can also change the gradient, the stroke, the corners and the
  effects, and the change is gradual.
- Paste pictures: a screenshot, an image of the browser, or PNG and JPEG files copied in
  Windows. They go where the pointer is, or in the middle of what you see when it is not over
  the canvas.
- In focus, the note of a layer no longer jumps from side to side while the zoom moves, and
  the zoom goes to where the layer is at that moment of the animation.
- In focus, the list of panels and the panels open over the timeline and not behind it. The
  curves can be let go there without being lost.
- In the clear interface the properties stay when a panel is let go, and the guide shows the
  whole place where a panel will be.
- The panel of the curves no longer has a gap in it, nor goes over the timeline.
- MCP: `set_paint_keyframe`, `remove_paint_keyframe` and `set_route`. Files are written with
  schema 13.
- Opening a `.dsg` file from Windows works once it is told to use `designer.exe`. Before, the
  program left without a word.
- In focus, the prototype says which state is seen, opens their list and goes back to the
  initial one. The notes point at the layer where that state has it.
- A panel that opens where another one is joins it in tabs, and the pages and the states are
  not lost when they open with the layers closed.
- Drag the curves out from beside the timeline by their tab.
- Space plays and stops the animation wherever the focus is. Enter presses the focused button.
- The points of a path are picked from 10 pixels away, and the blue line of a handle moves it.
- Panels and the tool bar step aside for the zoom. It does so for the ones that keep their
  place, also when they grow.
- Animate without leaving the moment you see: choose and move layers on the canvas at any
  time. What has keys gets a key there; what has none changes in the design. The button to
  edit the base is gone, as it is not needed.
- In prototypes the canvas chooses and moves layers too, and it is always live: in the
  initial state the pointer hovers and clicks as it would in the design. What is dragged or
  changed is always the state chosen, and Escape or a click outside goes back to it. A new
  interaction starts like the design and leaves you in its state, to change that layer or any
  other. In the initial state you change the design itself.
- A layer that changes on hover also answers to its click.
- Drag a number of the properties to change it, not only its name.
- Drags no longer stop over a floating panel: the marker of the timeline follows the pointer.
- Drop the curves on the right of the timeline to have them there again.
- When the pen closes a path, keep the button down and drag to curve the last line.
- Lines without a fill can be picked from 6 pixels away, at any zoom.
- The map grows with its panel. The zoom goes from 0.1% to 25600%; its controls can be moved
  by their handle, use the corner under a short panel, and are not covered by one.
- Notices have a button to close them. The ones that only inform leave by themselves; errors
  stay.
- The properties say what a layer does when its frame changes size.
- Ctrl+F4 closes the project, like Ctrl+W.
- Find layers in the tree by a part of their name, with or without accents, or by their
  kind: frames, texts, images and components.
- Mark layers with one of five colors from their menu, and see only the marked ones. The
  marks are saved with the document and change nothing of the design. Files saved with
  this version cannot be opened by an older one.
- The menu of a layer also opens with Shift+F10 or the menu key, and the arrows go
  through it.
- MCP: `set_mark`.
- Arrange the panels at hand. Carry one by its tab, or the whole group by its heading, to
  join it with others in tabs, put it over or under them, at an empty side, or leave it
  floating; the place where it would land lights up. Escape puts it back. Drag the edges
  to resize, and double click them for the usual size. The menu of the tab does the same
  with the keyboard. Each mode keeps its own arrangement.
- The pages, the layers, the properties, the timeline, the states and the interactions can
  be closed, and opened again from the menu of panels where they were.
- Choose an arrangement from its button of the header: at hand, at the right, clear or
  focus, each with a drawing of what it does. Save your own ones, give them a name, and
  use them in any mode. Another button goes back to the original. A notice lets you undo it.
- In clear, the layers and the properties are moved like any other panel. Bring one near
  another to join it over or under, or drop it on a heading to share the tabs; joined ones
  move together. Drag a corner to resize, and double click a tab to fold the panel to its
  heading. The design goes to the middle of the room that is left.
- In focus, a button at the left opens the layers, floating, and the properties are a
  panel as well. Go from one piece to another in the tree. The piece, its notes and the
  strip of the pieces beside are centered in the room the panels leave, and none covers
  another.
- Files saved by any earlier version open with all they had. One written by each of the
  thirteen versions of the format is kept and tried in every check.
- The curve editor is a panel too, in a tab beside the timeline.
- Turn layers. Drag from just outside a corner: a dial shows how far, it stops at
  whole degrees and easily at eighths of a turn. Shift goes by 15° and Ctrl by
  tenths. Type the angle in the properties, or give a quarter turn with its two
  buttons. Several layers turn together around their center. What is turned is
  resized, edited and exported as it is seen.
- The angle can be animated, also more than one turn, and changed by the states of
  a prototype.
- Turned layers of Figma keep their angle. Before they stayed straight, or became
  outlines. Only mirrored and slanted ones are told as lost.
- MCP: `set_rotation`, and `rotation` in the keys of an animation and in the changes
  of a state.
- GPUI is no longer part of the project, nor can it be chosen when building: the
  interface is drawn only by Designer's own engine.
- Export a page to PDF, each frame in a sheet of its own size, in the same window as
  PNG and SVG. Drag the sheets to change their order, press the number of one to leave
  it out, see them all at once, or put the whole page in a single sheet. What is in no
  frame can go in a last sheet. Shapes stay sharp at any size and the texts can be
  selected and searched, or go as outlines. Shadows and blurs go as pictures.
- MCP: `export_file` also writes a PDF, with `sheets` for the frames and their order
  and `one_sheet` for everything in one.
- A new import window. Drop a Figma file or choose it, look at its pages before
  opening them, and see each font arrive in its own letters while the drawing
  changes with it. For a font that is in no catalog you choose which one to see it
  with. What changes on import is grouped, and pointing at a group marks its layers
  in the drawing. A file that cannot be read says why and what to do.
- Interactions of Figma that are left out are now told, as the other losses are.
- MCP: each warning of an import says its `kind` and the layer (`node`) it is about.
- A document imported from JSON takes the name of the file in Figma.
- The font picker writes each name with its own font, installed or from a catalog.
- Importing looks for the fonts that are not installed in Google Fonts and
  Fontsource and keeps those it finds in the document. It says which ones it did
  not find; those texts are drawn with another font.
- Export a page or a layer to PNG at one, two or three times its size, and to SVG
  with its texts as outlines or editable: `Ctrl+Shift+E`, the menu of the file or
  the menu of a layer. The window shows what will come out and says what an SVG
  cannot hold.
- MCP: `render_image` gives the assistant a picture of a page or a layer, and
  `export_file` writes a PNG or an SVG.
- Curves are smoother on the canvas and in what is exported.
- Pages with very many letters or shapes in view at once are drawn where they came
  out blank. There is still a limit, about half as far again.
- Fix gradients whose first color is not at the start, or with transparent colors:
  they now look as in Figma and in an SVG.
- Export an animation to MP4 (Windows only), GIF, APNG or single PNG frames.
- Three interfaces: at hand, clear, with everything floating over the canvas, and focus,
  one piece at a time. A quick wheel with the actions you choose, and a bar beside the
  selection with what it needs most.
- Panels for each mode, that open only when wanted. Gradients and animation presets can be
  saved in the document.
- Eight more color themes, eighteen in all, and a button that keeps proportions.
- If the application closes because of an error, it keeps a report of what happened.
- Several windows, each a workspace: its projects, their order and its size come
  back on their own. `Ctrl+Shift+N` opens one, the menu of a tab moves the
  project to another with its undo history, and the documents window lists them
  to open, name or take off the list. The files are never touched.
- Starting the program again opens a window of the one that is running, and
  opening a file adds a tab to the window used last. The last workspace is there
  when it starts.
- The undo history shares the layers that did not change: 200 edits of a page of
  10,000 layers take 23 MB instead of 853.
- Pages with many large pictures draw all of them, without the pause when they
  open and with half the memory. Each is read apart, at the size it is seen, and
  only the blocks in view go to the graphics card. Close up it is as sharp as
  the file.
- What is out of view is no longer drawn: with a part of a page of 10,000 layers
  on screen, a frame takes a quarter of what it took.
- Several projects in one window, each in a tab with its own undo history, view
  and selection. The bar is at the side, with three letters of the name, or at
  the top, with whole names that shorten as it fills: Settings, Appearance.
  Drag to reorder, `Ctrl+Tab` to change and `Ctrl+W` to close.
- New, open, recent and import open a tab instead of replacing the document.
  Closing asks project by project, and each is recovered on its own.
- MCP: `list_projects`, `activate_project` and `open_project`.
- The interface is drawn by an engine of our own, `designer-ui`, instead of
  GPUI. It looks the same.
- If the graphics driver stops or is updated, the window goes on with the
  document as it was.
- Without a graphics card the program opens and draws with the processor,
  slowly.
- Fix a text being written that was lost, without a question, when closing the
  window or opening another document.

## 0.1.0-preview.4 — 2026-12-22

- Add shadows and blurs: drop and inner shadows, blurring a layer and blurring
  what is behind it. They are in the properties, in the MCP operation
  `set_effects` and in what is imported from Figma.
- Add `scripts\build.ps1`, which builds the two executables and deletes the
  rest of what Cargo leaves in `target`.
- Fix pictures that vanished while dragging a layer.
- A layer dragged out of its frame goes to the frame under the pointer, or to
  the page, so it is no longer hidden. Dragging a part of an instance moves the
  whole instance.
- Fix the access violation when closing with unsaved changes and discarding
  them.
- Resize layers on the canvas by their corners and edges, several at once.
  Shift keeps the proportions and Alt resizes from the center.
- Line up layers with the ones beside them and their frame while dragging, with
  the distance between them. Ctrl turns it off and Shift keeps to one axis.
- Copy, cut and paste layers (Ctrl+C, Ctrl+X, Ctrl+V), also between pages,
  documents and windows, with their images and fonts. Animation is not copied.
  New MCP operation `insert_node`.
- Choose Spanish or English for the interface in the settings. Import warnings
  follow it too.
- Open Figma `.fig` files directly, from the Import screen, by dropping one on
  the canvas or through MCP, with pictures, components and styles. No token,
  script or folder is needed. JSON is still accepted.
- Import linear and radial gradient fills from Figma.
- Import much more of a Figma file: vectors and icons, pictures from a folder
  beside it, corner radii of frames, borders on some sides, inside or outside,
  and the page color. The report includes several losses that were silent.
- Fix imported files whose layers moved or changed size with the first edit.
  Instances keep the sizes, places and icons of their own.
- Add Fontsource to the font search, with hundreds of open fonts that Google
  Fonts does not have. Large families bring only their most used weights.
  Fonts download several files at a time, and a text fits its new font at once.
- Frames and images can have round corners. Files are written with schema 9,
  which preview 3 cannot open.
- Use much less memory in Documents: its miniatures hold small copies of the
  pictures, made in the background.
- Harden what comes from outside: a document cannot unpack to more than 512 MB
  of pictures and fonts, fonts are only downloaded over HTTPS, and `save_as`
  over MCP only writes `.dsg` files.
- Keep the MCP connection of the app working after a client leaves early.

## 0.1.0-preview.3 — 2026-12-22

- Redesign the interface around three modes, Diseñar, Animar and Prototipar,
  each with its color. Documents, Import and Settings float over the project,
  and a plain start opens the last document behind Documents.
- Gather the drawing tools in one bar that docks to any edge or stays anywhere
  on the canvas.
- New logo and start screen, and motion that follows the system's animation
  setting.
- Show one row per animated property in the timeline, and set the duration and
  curve of prototype interactions.
- Select several layers by dragging on the canvas or over the layers panel, or
  with Ctrl, and move, edit, reorder, duplicate or delete them in one undo
  step. Fold layers with content and use a right-click menu; new MCP operation
  `duplicate_node`.
- Fix large pages with nested clipping frames that rendered blank.
- Fix a crash with long names cut by the width of a panel.
- Move layers in the hierarchy by dragging them in the layers panel, which
  scrolls near its edges.
- Group and ungroup layers (Ctrl+G, Ctrl+Shift+G, the layers panel and the
  right-click menu). A click takes the whole group, a double click goes in and
  Ctrl+click takes any single object.
- Duplicate, reorder and recolor pages, with a right-click menu and dragging;
  the canvas color is shown while no layer is selected.
- Drag layers in large documents without repeating the work of every page on
  each mouse event.
- Fix choosing a font for a text that was still being typed, which failed with
  "Valor no válido" for every font.
- Choose colors in a palette for fills, strokes, the canvas, saved colors and
  prototype states: shades, hue, opacity, base colors, the page's colors and
  the saved ones.
- Fill layers with linear, radial, angular and custom gradients of 2 to 16
  colors, each with its opacity. In a custom gradient every color is dragged
  to its place, in the palette or on the layer. Write `.dsg` schema 8;
  versions 1 to 7 still open.
- Align several layers and lay them out in a centered row or column with a
  gap, or spread them evenly.
- Repaint only the moving layers while dragging on pages with many layers.
- Ten color themes, each light and dark: Ciruela, Mar, Frambuesa, Crema,
  Bosque, Cobalto, Medianoche, Grafito, Arcilla and Lavanda. A theme tints
  the panels and the canvas surroundings too; Crema and Lavanda have a light
  header.
- A button in the layers panel folds the whole tree down to its outermost
  layers, or unfolds it.
- Explain what components and saved styles are for in their panel.
- New MCP operations: `set_gradient`, `move_node`, `group_nodes`, `ungroup_node`,
  `duplicate_page`, `reorder_page` and `set_page_background`.

## 0.1.0-preview.2 — 2026-12-21

- Keep the builder's folders out of the packaged executables.
- Fix Esc, Delete, Backspace and Shift+A doing nothing after a click on the
  canvas: it kept the keyboard focus of a text field even when not typing.
- Move components and styles from their own screen to a collapsible panel under
  the properties; `--screen components` is gone.
- Add, rename (double click) and delete pages, also through MCP as
  `add_page`, `rename_page` and `delete_page`.
- Resize the page list, the layers panel, the inspector and the timeline by
  dragging their edges; sizes are remembered and a double click resets them.
- Hide or show a layer in one prototype state from the preview; the checkbox
  changed the design in every state.
- Fade layers that a prototype state shows or hides instead of switching them
  when the transition ends, and keep the properties in reach of a long layer
  list in the preview.
- Add the Designer logo as window and executable icon and in the navigation
  bar, and a start screen while the canvas is prepared; a click or a key skips
  it.
- Start in about 0.6 s instead of 13 to 17 s in the release build: the GPU and
  its shaders are prepared away from the interface thread, and only for the
  antialiasing mode in use. The canvas follows about 4 s after launch.
- Show the zoom level as soon as the canvas appears, and stop starting UI
  Automation from triggering a nested paint (`RefCell already borrowed`).
- Add strokes to every drawable layer, a pen tool with on-canvas anchor and
  handle editing, shape conversion to paths, shape keys in the timeline and an
  editable cubic-bezier easing curve. Write `.dsg` schema 5.
- Add text styles with automatic sizing, a text tool that edits on the canvas,
  and PNG/JPEG images stored as content-addressed document assets. Write
  `.dsg` schema 6.
- Add a font picker with installed families and the Google Fonts catalog.
  Catalog fonts are downloaded on request, cached per user and embedded in the
  documents that use them; see `THIRD_PARTY_NOTICES.md` for their licenses.
- Add auto layout (rows and columns with gap, padding, alignment and hugging or
  filling children) and resize constraints. Write `.dsg` schema 7; versions 1
  to 6 remain readable.
- Add components, variant sets and instances with overrides, reset and detach,
  and linked local color and text styles.
- Import Figma auto layout, constraints, components, instances, local styles and
  solid strokes, and offer all of the above through MCP transactions.
- Add a hardware benchmark through the application's own canvas path:
  `designer --benchmark N [--frames N] [--report FILE]` with a generated
  scene (`designer_core::benchmark`), frame-interval, canvas, shell and
  accessibility distributions, adapter and driver, and transaction cost with
  and without instance propagation. First results in `docs/benchmark.md`.
- Add `scripts/package.ps1`: release zip with both executables, license,
  notices, per-crate license texts from Cargo.lock, version metadata and
  SHA-256 checksums. The release `designer.exe` no longer opens a console.
- Fire preview interactions on the layer under the pointer and on its
  ancestors, so a hover or click set on a card works over its photo or text.
- Give the interface depth: bars, panels and floating surfaces on distinct
  tiers, a soft shadow under tooltips and the active tab, a quiet tint for
  the selected page or layer, semibold section titles, and the status
  message at the end of the tool bar instead of an empty band.
- Build only the visible rows of the layers panel, rebuild the accessibility
  tree only when its inputs change and compute raise/lower availability for
  the selected layer only: 5,000-layer panning went from 784 ms to about
  19 ms per frame on the reference machine.
- Rewrite the fork guide around the identity module and the release
  procedure around the package script; add a release review.
- Keep new variants from covering siblings and mark mains and instances in
  the layers panel; layers inside instances show read-only geometry.
- Add a pure single-line editing state with UTF-16 replacement ranges,
  composition replacement, selection, deletion, commit and cancellation tests.
  Connect it to a GPUI input handler and editable inspector, with clipboard,
  composition, commit/cancel, validation and session undo support.
- Add per-user preferences persistence (`<data_dir>/preferences.json`), a
  versioned JSON schema, recent-document tracking and automatic crash recovery
  under `<data_dir>/recovery/`, with startup recovery/discard prompts and
  periodic snapshots for dirty documents.
- Connect recent documents to the Documents screen and show the live MCP pipe
  and client command forms in Preferences.
- Add layer visibility/lock/order controls, locked-selection deletion protection,
  prototype-state property overrides and reset controls, and AccessKit SetValue.
  Graphical IME and screen-reader validation remains pending.
- Extend the operation serialization round-trip fixture to cover all five
  new editor operations.
- Centralize application identity and per-user data-directory resolution.
- Add undoable corner-radius, visibility, locking, sibling-order and frame-clip
  operations, including MCP capabilities and transaction support.
- Write DSG schema 4, retaining readers for versions 1 to 3 and defaulting
  legacy frames to unclipped. Render ancestor frame clips and honor them in hits.
- Honor Figma frame clipping and enable clipping for newly drawn frames.
- Add screen/document transform round trips, bounded pointer-anchor zoom math,
  interactive zoom/pan, arrow navigation across layers, recent documents,
  prototype states and timeline sequence/keyframe rows, per-user preferences
  and crash recovery snapshots.

- Add Windows live MCP attachment with `--connect`/`--pipe`, capability discovery,
  bounded local pipe clients and drag/prompt mutation rejection.
- Hold OS advisory sidecar locks for file-backed sessions, including headless MCP.
- Extract a pure AccessKit tree builder, add all-screen semantics, focus actions
  and unchanged-tree caching. Manual screen-reader validation remains pending.

- Establish an MIT-licensed Rust workspace and English project documentation.
- Add deterministic Vello feasibility-scene construction and input tests.
- Record the required graphics gate and explicitly unimplemented editor features.
- Add `designer-gpu-bridge`: shared Direct3D 12 render targets with fence-based
  hand-over, and a probe that composites Vello inside a GPUI window.
- Vendor GPUI 0.2.2 with a Windows external-texture patch (`vendor/README.md`).
- Verify translucent canvas content and deferred GPUI elements over the canvas.
- Add `designer-core`: typed document tree, validation and a sample document.
- Add page display lists and Vello scenes to `designer-render`.
- Add the `designer` application shell: navigation, read-only layers, canvas
  and properties, timeline placeholder, light/dark themes, narrow layout and
  keyboard focus.

- Add in-process sessions with atomic commands and bounded undo/redo history.
- Add validated `.dsg` save/open and native file dialogs with unsaved-change prompts.
- Add frame/rectangle/ellipse drawing, hit testing, moving and deleting layers.
- Keep the status row fixed so command messages do not shift the canvas during drags.
- Add basic timeline playback, keyframe editing, duration controls, and
  linear/constant interpolation with undo/redo and `.dsg` persistence.
- Add ease-in, ease-out and ease-in-out interpolation presets with a timeline
  curve preview.
- Add nested animation sequences with local clocks, one-shot playback, and
  held end states.
- Add normalized line/cubic path geometry, rendering, hit testing, and
  same-topology morph keyframes on page and sequence timelines.
- Write the updated `.dsg` path/morph schema as version 2 while continuing to
  read version 1 documents.
- Write the interactive prototype-state model as `.dsg` schema version 3 while
  retaining readers for versions 1 and 2.
- Add hover/click prototype states and a transition preview in S05.
- Add a structured Figma JSON importer with explicit loss reports and safe
  handling of unsupported or over-limit content.
- Add a headless `designer-mcp` stdio server with revision-checked atomic
  transactions, save/import/history tools and evaluated still snapshots.

There is no released editor binary.
