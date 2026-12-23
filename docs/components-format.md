# Components, variants and instances (schema 7)

A node may carry `"component"`, tagged by `"role"`:

| Role | Node | Meaning |
| --- | --- | --- |
| `main` | frame | A main component. `properties` holds variant values, e.g. `{"Estado": "Hover"}`. |
| `set` | frame | Groups the variants (mains) of one component. Created by `add_variant`. |
| `instance` | frame | Follows `main` (any page). `overridden` lists properties of the instance frame kept on sync. |
| `copy` | any | A layer inside an instance. `source` is the main's layer it copies; `overridden` lists properties it keeps. |

Overridable properties: `fill`, `stroke`, `opacity`, `visible`, `text`,
`text_style`, `image`. Editing one of them on an instance or a copy (with
the normal `set_*` operations) records the override automatically.

Four more are recorded only by the Figma importer: `bounds` (a layer's own
place and size), `layout`, `shape` (its kind: corners, path or picture) and
`children` (its own layers, such as those of a swapped icon, which are then not
linked to the main). `reset_overrides` gives them up, and so does choosing
another main with `set_instance_main`.

Every transaction rebuilds every instance from its main before layout is
resolved: the instance frame takes the main's kind, fill, stroke, opacity,
visibility and auto layout (unless overridden) and keeps its own position,
size, name and constraints; its children are rebuilt as copies of the
main's children. A copy keeps its identifier as long as its source exists;
after `set_instance_main` (a variant swap) layers are matched by name and
kind, so their overrides carry over. Copies that disappear are removed
from animation and prototype data. Instances inside main components settle
over up to 8 passes.

Inside an instance, structure follows the main: moving, resizing,
renaming, reshaping, adding to or deleting copies is refused
(`InsideInstance`). The instance frame itself can be moved, resized and
deleted. An instance whose main no longer exists keeps its last content
(a missing dependency) and stays valid. A main may contain instances of
other mains but not other mains, and never an instance of itself.

Operations: `create_component`, `add_instance`, `detach_instance`,
`reset_overrides`, `set_variant_properties`, `set_instance_main`,
`add_variant` (wraps a main outside a set in a new auto layout set and
numbers the variants with a `Variante` property).

# Local styles (schema 7)

`document.styles` holds `colors` (`{ name, color }`) and `texts`
(`{ name, style }`), keyed by a style id shared by both kinds. A layer's
`styles` object links `fill`, `stroke` (color styles) and `text` (a text
style). Every transaction first copies each linked style's value into the
layer (a text keeps its own box mode), then rebuilds instances and resolves
layout, so editing a style updates every linked layer and instance. Setting
a linked fill, stroke or text style by hand unlinks it; deleting a style
keeps the layers' values and removes the links. In an instance, linking a
copy is an override and the link travels with it.

## Saved gradients and presets (schema 10)

A color style can have a `gradient`, which the fills linked to it take; its
`color` is then the first color, which is what strokes take. Updating a style
without a gradient makes it a plain color.

`styles.presets` holds `{ name, look }`, with ids shared with the other kinds.
A `look` is what a layer looks like whatever its size, place and content:
`fill`, `gradient`, `stroke`, `corner_radius`, `effects`, `opacity` and, from
a text, its `text` style. Giving it to a layer (`apply_preset`) copies what the
layer can have and removes its links to other styles.

A layer's `styles.preset` says which preset it looks like. It is not a live
link: changing the preset leaves the layer as it is and removes the mark, and so
does changing the look of the layer by hand. To change them all, send
`update_preset` and an `apply_preset` for each one in the same transaction.

Operations: `add_preset`, `update_preset`, `apply_preset`; `delete_style` also
deletes presets.

## Operations

Operations: `add_color_style`, `add_text_style`, `update_color_style`,
`update_text_style`, `delete_style`, `link_style` (with `style: null` to
unlink).
