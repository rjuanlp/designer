# Text and image model (schema 6)

Text layers store `content` and `style`. Missing styles use Segoe UI, size 16,
weight 400, upright, automatic line height, zero letter spacing, left alignment,
and fixed sizing to preserve legacy bounds. `TextStyle::default()` for new text
created by the UI/MCP still uses automatic width. Enum values use snake case.
Line heights use an adjacent
tag: `{"unit":"auto"}`, `{"unit":"percent","value":120}`, or
`{"unit":"pixels","value":24}`. Text color remains the node fill.

Image nodes reference a lowercase SHA-256 identifier and use `fill`, `fit`, or
`stretch` scale mode. Their node fill is ignored. Encoded PNG/JPEG bytes are
shared by `Arc` in document/history snapshots; document JSON contains only the
asset map's identifiers and format/width/height metadata. The core inspects
headers using imagesize without decoding pixels.

Schema 6 archives store referenced assets at `assets/<id>.png` or `.jpg`, with
ZIP Stored compression. Saving filters unused assets from a clone, preserving
the live document and history. Readers bound each asset read, verify its hash,
format, and dimensions, and only then validate the document. Versions 1–5
remain readable. Recovery snapshots use this same archive path.

`add_image_asset` uses standard base64 in JSON. It can precede `add_node` in a
single transaction. Text/image setters include the target page, consistently
with existing operations. Duplicate asset registrations are no-ops.

Hosts may install an engine `TextMeasurer`. Session commits measure text touched
by add, text, style, or bounds operations on the draft before final validation.
AutoWidth measures both dimensions without wrapping; AutoHeight measures height
at the current width; Fixed retains bounds. Non-finite measurements retain the
previous draft bounds. No measurer means no automatic bounds changes. The MCP
bridge calls this same session commit path. Replacement sessions retain the
host measurer. Text and image rendering and editing UI remain pending.
