# Auto layout and constraints (schema 7)

Every node may carry a `layout` object; it is omitted when every setting is
the default, so older documents read unchanged. Schema 7 is written because
a schema 6 reader would silently drop the field.

```json
"layout": {
  "auto": {
    "direction": "horizontal",
    "gap": 10,
    "padding": { "top": 10, "right": 10, "bottom": 10, "left": 10 },
    "align": "start",
    "justify": "start",
    "hug_width": true,
    "hug_height": true
  },
  "horizontal": "left",
  "vertical": "top",
  "fill_width": false,
  "fill_height": false,
  "absolute": false
}
```

- `auto` is allowed on frames only. Children that are visible and not
  `absolute` are placed along `direction` (`horizontal` or `vertical`) with
  `gap` between them (negative overlaps) inside `padding`. `align` (`start`,
  `center`, `end`) places them across the axis; `justify` (`start`,
  `center`, `end`, `space_between`) distributes them along it when no child
  fills. `hug_width`/`hug_height` make the frame follow its content.
- A child's `fill_width`/`fill_height` take the remaining main-axis space
  (shared equally) or the whole cross axis; a hugging axis cannot be filled.
- `horizontal` (`left`, `right`, `left_right`, `center`, `scale`) and
  `vertical` (`top`, `bottom`, `top_bottom`, `center`, `scale`) apply to the
  children of a frame without auto layout when the frame's size changes
  through `set_bounds`, recursively.

Layout is resolved at the end of every transaction (after text measurement),
innermost frames first, so stored bounds are always resolved. One
`set_layout` operation replaces a node's whole `layout`.

Known limits: animated or prototype-state sizes do not re-run layout or
constraints when previewed; an auto-height text that fills the width of an
auto layout frame is measured at its previous width.
