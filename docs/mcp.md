# MCP integration

`designer-mcp` is a local MCP server using the `rmcp` stdio
transport. Build it with `cargo build --release -p designer-mcp`, then launch
the resulting executable directly from the MCP client. It opens the sample
document by default or a `.dsg` file supplied with `--open`.

The desktop shell also includes tooltip-only icon buttons, interactive zoom/pan
controls, keyboard arrow navigation for layers and tabs, and the newer editor
operations `set_corner_radius`, `set_visible`, `set_locked`, `reorder_node`
and `set_clips_content`.
Preferences display the active named pipe and both live (`--connect`) and
headless (`--open`) client command forms. Opened and saved documents are tracked
in the desktop shell's recent-document list.

The desktop shell can have several windows. Every tool works on the one used
last, and `list_projects` lists only its projects. `open_project` brings the
window that already has the file to the front and says so.

A window can have several projects open. Revisions are never shared between
them, so an edit meant for one is refused when another is shown. Without a
window (`--open`) there is a single project, and the other two project tools
are refused.

## Tools

| Tool | Purpose |
| --- | --- |
| `describe_capabilities` | Transport mode; written schema; operation discriminators; prototype triggers; unsupported features. |
| `read_document` | Read the full document, current revision, file path, dirty state and history availability. |
| `apply_transaction` | Apply an array of typed `designer_core::Operation` values atomically, guarded by `expected_revision`. |
| `new_document` | Replace the current document with a new empty document as one undoable change. |
| `undo` / `redo` | Move history at an expected revision. |
| `save` / `save_as` | Save the current document. The path must end in `.dsg`. |
| `list_projects` | The projects open in the window: identity, name, file, unsaved changes and which one is shown. |
| `activate_project` | Show one of them. Every other tool works on the project shown, and its answer names it. |
| `open_project` | Open a `.dsg` file in a tab, or go to the tab it already has. Without a path, a new project. |
| `import_figma_json` | Import a Figma `.fig` file, or structured JSON with the pictures of a folder beside it ([details](figma-migration.md)), replace the current document as one undoable change and return the loss report, whose warnings say their `kind` and the `node` they are about. The window then looks for missing fonts, and adding them changes the revision once more. |
| `render_snapshot` | Evaluate a page at an explicit time and return its still document tree without requiring a GPU. |
| `render_image` | A PNG picture of a page, or of one layer alone (`node_id`), at `time_ms`. Without `scale` it is at most 2,000 pixels wide or high. |
| `export_file` | Write a page or a layer to an absolute path ending in `.png`, `.svg` or `.pdf`. `scale` is for PNG and `editable_text` for SVG and PDF. A PDF of a page has one sheet for each frame, by rows; `sheets` says which layers and in which order, and `one_sheet` puts all in one. An existing file is kept unless `overwrite` is set. |

`apply_transaction` accepts the current serialized `Operation` enum, including
node geometry/fill/opacity, keyframes, nested sequences, morph keys and
interactive prototype states. A transaction either commits fully or leaves
document and history untouched; one transaction creates one undo entry. A
stale revision returns a conflict. Read the document again before retrying.
`set_paint_keyframe` (`page`, optional `sequence`, `node`, `time_ms`, `value`, optional
`easing`) keys a fill, an outline or the effects, and `remove_paint_keyframe` takes the
`part` away at a time. `set_route` (`page`, optional `sequence`, `node`, `bends`, optional
`faces`) bends the way of a node between the keys that both its `x` and `y` have; an empty
list makes it straight again. Their values are those of the
[format](dsg-format.md#the-look-in-animations-and-states-schema-13).
The editor operations also include `set_corner_radius` (rectangles only),
`set_visible`, `set_locked`, `reorder_node`, and `set_clips_content` (frames only).
Each takes `page` and `node` IDs plus its named value (`corner_radius`, `visible`,
`locked`, `index`, or `clips_content`). Reordering uses zero-based paint order
within the current parent, clamps to the last sibling and never reparents.
`duplicate_node` (`page`, `node`, optional `dx` and `dy`) copies a node with its
descendants and animation right above it. Copies of a main component are plain
frames, and prototype interactions are not copied.
`insert_node` (`page`, optional `parent`, `node`) adds a complete node with its
descendants in one step. Every node gets a new identifier, whatever the given
one, and links to components or styles that the document lacks are undone.
`move_node` (`page`, `node`, optional `parent` and `index`) puts a node inside
another frame or group, or on the page without `parent`, keeping its position on
the page; `index` is the place in paint order once the node has left its old one.
`group_nodes` (`page`, `nodes`, `name`) wraps nodes in a new group in the place of
the topmost one, and `ungroup_node` (`page`, `node`) replaces a group or a plain
frame with what it holds. A group is refitted when its direct children change,
and `set_bounds` with another size stretches its children.
`set_mark` (`page`, `node`, optional `mark`) marks a node with a color in the lists:
`pink`, `yellow`, `green`, `blue` or `purple`. Without `mark` it takes the mark out. It
changes nothing of the design.
`set_rotation` (`page`, `node`, `rotation`) turns a node, with what it holds, by
degrees clockwise around the center of its bounds. The bounds are those it has
before turning, and an auto layout gives it the room it takes once turned.
Pages are managed with `add_page` (`name`, optional `background`; it gets the
highest page identifier plus one and goes last), `rename_page` (`page`, `name`)
and `delete_page` (`page`; the last page cannot be deleted). `duplicate_page`
(`page`, `name`) copies one right after it, `reorder_page` (`page`, `index`)
changes its place in the list and `set_page_background` (`page`, `background`)
its canvas color.
Radius must be finite and nonnegative. These operations share atomic validation,
revision checks and undo/redo with the other operations and are advertised by
`describe_capabilities`. Locks protect canvas interaction; agents can still
explicitly modify locked nodes.
Malformed operations, invalid documents, import failures and save errors are
returned as tool errors. Stdio is reserved for MCP messages; diagnostics are
not written to stdout.

Without `--connect` the process owns a headless `Session`. On Windows, `--connect`
attaches to the running GUI over the local named pipe `\\.\pipe\designer-session-v1`.
`--pipe NAME` overrides the full pipe path and requires `--connect`. `--open` and
`--connect` are exclusive. Requests execute on the GUI thread with shared revision
and undo history. An absent server returns a tool error.

The GUI rejects mutations during a canvas drag or unsaved-changes prompt;
read-only tools remain available. Finish the interaction and reread before
retrying. A second GUI instance opens with an MCP-server-failed status. The
pipe rejects remote clients, bounds active connections to eight, limits
request size and applies a ten-second request read timeout.

File-backed Sessions hold exclusive OS sidecar locks. A headless `--open` cannot
independently open a document held by the GUI; use `--connect`. Save As locks the
destination before writing. Stale sidecars do not block access. See
[format](dsg-format.md).

The tools cover the current model: geometry, fills, gradients (`set_gradient`,
see [format](dsg-format.md); `set_fill` removes the gradient) and strokes,
shadows and blurs (`set_effects`, which replaces them all), paths, text,
images (`add_image_asset` takes base64 and may precede the `add_node` that uses
it in the same transaction), auto layout, components and instances, color and
text styles, keyframe animation and prototype states; `describe_capabilities`
lists every operation. Selection and view state are
not available. `render_snapshot` takes `page_id` and `time_ms` and returns
evaluated model data; `render_image` gives the picture.
Both picture tools need a graphics device, and `notes` in their answer says what
the file could not hold. There is no shell or script execution tool.

In the preview, pointer events reach the layer under the pointer and every
ancestor, innermost first, so a transition on a card fires while the pointer
is over the card's photo or text. Node ids are assigned in order from the
document's `next_node_id`, so one transaction can add a container and its
children.

## Client configuration examples

Replace `YOUR_USER` and the example document path with local absolute paths.
First build the release binary; the examples do not invoke Cargo or require a
shell wrapper.

Codex `config.toml`:

```toml
[mcp_servers.designer]
command = "C:\\Users\\YOUR_USER\\source\\Designer\\target\\release\\designer-mcp.exe"
args = ["--connect"]
```

Claude Code `.mcp.json`:

```json
{
  "mcpServers": {
    "designer": {
      "command": "C:\\Users\\YOUR_USER\\source\\Designer\\target\\release\\designer-mcp.exe",
      "args": ["--connect"]
    }
  }
}
```

## Basic workflow

1. Start the server for the target `.dsg` and call `read_document`.
2. Apply one or more typed operations with the returned `revision`.
3. If a revision conflict occurs, reread and reconcile; never blindly replay a
   stale transaction.
4. Call `save`, stop the server, then restart with the same `--open` path and
   verify the reopened document.

The stdio integration tests exercise initialization, `tools/list`,
`tools/call`, a successful transaction, a stale-revision error and a
create-animate-save-reopen round trip. Unit tests cover advertised tool
registration and atomic transaction failure. Windows integration tests also launch the real binary with
`--connect` `--pipe`, verify reads/transactions/conflicts/undo and missing-server
errors. Prototype overrides are tested through the MCP transaction handler.

AccessKit exposes all-screen navigation and controls, design layers and
read-only inspector values, prototype state selection, import summary,
theme/timeline toggles and polite status. Focus and stale-target handling are
supported; unchanged trees are not republished. Only root bounds are supplied.
Per-control rectangles are omitted. The tree and its actions were checked
with a UI Automation client; speech output in Narrator or NVDA has not been
checked.
