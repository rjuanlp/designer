# DSG format — schema 13

A `.dsg` file is a ZIP archive with:

| Entry | Content |
| --- | --- |
| `manifest.json` | `format: "designer-dsg"`, `schema_version: 13` and a generator string. |
| `document.json` | The document in UTF-8. Identifiers survive save and open. |
| `assets/<sha256>.png`, `.jpg` | Images used by the document. |
| `fonts/<sha256>.ttf`, `.otf` | Embedded fonts used by the document. |

Details are in [text and images](text-images-format.md),
[layout](layout-format.md) and [components and styles](components-format.md).

Writes always use schema 13. Versions 1 to 12 remain readable; missing fields
take defaults that keep older documents looking the same. A newer schema is
refused. **The format is not frozen**: until it is, a new version may write
files that older builds cannot open. Do not use simultaneous writers.

## The look in animations and states (schema 13)

- `animation` and each sequence have optional `paint_tracks`. Each one has a `node`, a
  `part` (`fill`, `stroke` or `effects`) and `keys` with `time_ms`, `easing` and a `value`:
  `{ "part": "fill", "color", "gradient" }`, `{ "part": "stroke", "stroke" }` or
  `{ "part": "effects", "effects" }`. Without a `color` or a `stroke` there is none at that
  time, and it fades. Two gradients of the same kind blend stop by stop.
- The keys of an animation can have the `radius` property.
- `animation` and each sequence have optional `routes`. Each one has a `node`, its `bends`
  and an optional `faces`. A bend has the `time_ms` of a place, which is a key of both `x`
  and `y`, and the handles `before` and `after` of the curves that come and leave, measured
  from the place. The layer goes along the curve at the pace of the easing of its `x` key.
  With `faces` it also turns to where it goes, on top of its own `rotation`.
- The changes of a prototype state have optional `gradient` (with a `fill`), `stroke`
  (`{ "action": "set", "stroke" }` or `{ "action": "clear" }`), `effects` and
  `corner_radius`.

## Color marks (schema 12)

A layer has an optional `mark`: `pink`, `yellow`, `green`, `blue` or `purple`. It is left
out when there is none. It colors the layer in the lists, to find it, and changes nothing
of what is drawn or exported. The layers inside do not take it, and neither do the
instances of a main component: each layer has its own.

| Mark | Color |
| --- | --- |
| `pink` | `#FF7AA8` |
| `yellow` | `#FFC45E` |
| `green` | `#5FD3A6` |
| `blue` | `#6DB7FF` |
| `purple` | `#B79BFF` |

## Turned layers (schema 11)

A layer has an optional `rotation`, in degrees clockwise around the center of its
`bounds`, which are those it has before turning. It is left out when it is 0. The keys of
an animation can have the `rotation` property, and the changes of a prototype state a
`rotation`.

## Corners, borders and compound paths (schema 9)

- `frame` and `image` have an optional `corner_radius`, like `rectangle`. A
  frame that clips cuts its content with it.
- `stroke` has an optional `align`, `center` (the default), `inside` or
  `outside`, and optional `sides`, `{ "top", "right", "bottom", "left" }`, to
  draw only some of them on a frame, rectangle or image. Paths are always
  centered and closed around.
- `path` has optional `more` outlines (`start`, `segments`, `closed`), such as
  holes, and `even_odd` for that fill rule. Compound paths do not morph. Control
  points may be outside 0 to 1, since a curve can stay inside its box while they
  do not.
- Instances and their layers can also override `bounds`, `layout`, `shape` and
  `children`; see [components](components-format.md).

## Gradients (schema 8)

A layer's optional `gradient` is painted instead of its `fill`, which keeps
the first color: `{ "kind", "angle", "stops" }`. `kind` is `linear`, `radial`,
`angular` or `free`; `angle` is in degrees, clockwise, with 0 from left to
right. There are 2 to 16 `stops` in order, `{ "position", "color", "x", "y" }`,
all from 0 to 1. A `free` gradient ignores `position` and blends the colors by
their distance to `x` and `y`, which the other kinds ignore. Strokes, the
canvas and prototype states have plain colors only; saved colors can have a
gradient since schema 10 (see [components and styles](components-format.md)).

## Effects (schema 9)

A layer's optional `effects` lists up to eight shadows and blurs. Each has a
`kind` (`drop_shadow`, `inner_shadow`, `layer_blur` or `background_blur`) and a
`blur` radius from 0 to 1000, twice the standard deviation; shadows also have a
`color`, an `x` and `y` offset and a `spread`, which only frames, rectangles
and ellipses use. `visible: false` keeps one without drawing it.

## Validation

Documents are validated before writing and before becoming active. The reader
rejects malformed ZIP or JSON, missing entries, unsafe archive paths, invalid
model values, and assets or fonts whose hash does not match. Limits: 256 MiB for the
archive, 64 MiB for the uncompressed document, 64 KiB for the manifest and
4096 entries; each asset and font read is also bounded.

Save writes a sibling temporary file, flushes it and renames it over the
previous destination. A failed save leaves the session dirty and keeps the
previous file. Unsaved work is also kept in recovery snapshots, which use this
same format outside the document's folder. There is no published JSON schema.

See `crates/designer-engine/tests/dsg_contract.rs` for round-trip, corrupt,
future-version, invalid-model and unsafe-path tests.

## `Session` locks

A file-backed `Session` holds an exclusive OS advisory lock on `<name>.dsg.lock`
beside the document. The PID is diagnostic only; stale sidecars do not block
opening. Process exit releases the OS lock automatically. Opening locks before
reading; Save As acquires the new lock before writing and retains the old lock
until success. Repeated own-path saves reuse the lock. Contention returns
`DsgError::Locked` without modifying the file or either session. Drop attempts
sidecar removal while still locked; cleanup is best-effort. Do not delete live
sidecars. Low-level archive helpers do not provide session ownership.

Sidecars are removed best-effort only on Windows. On other platforms they
remain in place to avoid an unlink race between waiting and new lock owners.
