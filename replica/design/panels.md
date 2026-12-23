# Panels and layers tree: how to build them

What to build is drawn in [`propuestas/paneles-y-arbol.dsg`](../../propuestas/paneles-y-arbol.dsg),
approved by the owner on 2026-12-23. **The drawing is in charge.** This file says how to
look at it, what it cannot show, and when each step is finished. The order is that of the
[roadmap](../../ROADMAP.md). The owner chose on 2026-12-23 to build it before the alpha.

## Before each step: look, play, try

Do not start from a picture or from memory. The first version of the focus page was drawn
from a screenshot, without trying the app, and it was wrong.

1. **Open the drawing in Designer** and go to the page of the step (table below).
2. **Play its animation**: choose the page, go to Animate and press play. Stop it at each
   thing that moves. It shows what the pointer does, what lights up and what makes room.
3. **Try what the app does today** in the same arrangement and mode, with a copy of a
   document. What the drawing does not change stays as it is.
4. **Read the exact sizes** from the drawing, not from the pictures: open a copy with
   `designer-mcp --open` and use `read_document`; the layers have names (`Panel Capas`,
   `Cabecera`, `Pestaña Capas`, `Filtro Textos`, `Destino`, `Menú de disposiciones`).
   `render_image` with `time_ms` gives any moment of an animation.
5. When it is built, take the same screens from the app at 1440 x 900 and **compare them
   side by side** with the drawing. Write the differences in the build log.

If the drawing and the app cannot both be right, or something is not here, ask the owner.
Do not invent it.

| Page of the drawing | What it shows | Pictures in `panels/` |
| --- | --- | --- |
| 1 · Paneles | At hand, moving, tabs, one side, width, floating, animate, arrangements | `01` to `10` |
| 2 · Árbol de capas | Search, filters, color marks, dragging a layer | `11` to `14` |
| 3 · Animación en A mano | Move two panels, join them, save the arrangement | `15` |
| 4 · Animación en Despejado | Shorten, join below, fold and unfold | `16` |
| 5 · Animación en Foco | Fly, open the tree, go on to another piece, join, Esc | `17` |
| 6 · Extra: al animar | Taller timeline, narrower tree, curves taken out | `18` |
| 7 · Extra: al prototipar | Live taken out, layers joined with states | `19` |

The pictures only help to find the place. The numbers on the pages are of the animations.

## What the drawing simplifies

- **The inside of the panels.** Only the tree is redesigned. Properties, curves, timeline,
  states, interactions and live keep all that they have in the app.
- **Pages in clear** keep their miniatures and the button of all the pages, inside the
  Pages panel. The drawing only shows its tab.
- **The bar beside the selection, the zoom, the wheel and the menu that opens panels** stay,
  even where they are not drawn.
- **The labels in a white pill, the ring of a click and the `Esc` key** explain the
  animation. They are not part of the interface.
- **The flight in focus** uses pictures; the app keeps its own (`fly_to`, `motion::FLY`).
- **Small differences of size**: where `metrics` has a value within 2 px of the drawing, use
  `metrics`. The side panels start at `LAYERS_WIDTH` and `INSPECTOR_WIDTH`. The heading of
  every panel is 36 px, as drawn; `pieces::HEAD` is 32 today.
- **Colors** are roles of `Palette`, never values: panel `panel`, heading `row`, chosen tab
  and row `selected_soft`, search field `well`, an active filter `selected`, the lit place
  `accent` at 20 % with a 2 px border, floating cards `raised`.

## The steps

Every step works in the ten-thousand-layer benchmark without a slower frame, in light and
dark, in Spanish and English, with the keyboard, and with motion turned off in the system.
Buttons are icons with a tooltip.

### 1. Search and filters in the tree

Page 2, first screen. In `shell.rs` (`layer_list`) and `layers.rs` (`rows`).

- The search field is over the filters, and both stay while the rows scroll.
- It finds a part of the name, in any case and with or without accents. The part found is
  marked in the row. `Esc` or the cross empties it.
- One filter of kind at a time: frames, texts, pictures, components (mains and instances).
  Pressing it again removes it. Search and filter add up.
- While something is searched or filtered the rows are a flat list in the order of the
  tree, without arrows, and dragging a row is off. Emptying it gives back the same folds and
  scroll, with the selection in view.
- Without results, one line says so.
- The list still builds only the rows in view.

Finished when: searching in the benchmark page answers while typing, and picking a result
selects it on the canvas and leaves the search as it was.

### 2. Color marks

Page 2, second screen.

- Five colors and none. They are data of the document with fixed values, the same in light
  and dark: `FF7AA8`, `FFC45E`, `5FD3A6`, `6DB7FF`, `B79BFF`.
- A mark colors the icon and a 3 px line at the left of the row. It never changes what is
  drawn or exported.
- It is given from the right-click menu of the row, to all the selected layers, in one undo
  step. The children do not take it.
- The button with three dots shows only the marked layers. It is one more filter.
- An optional field of `Node`, left out when there is none, in the next schema version;
  older files open the same. Copies keep it, and it has its operation in MCP.

Finished when: marks survive saving, reopening, copying and undoing, a file of each older
version still opens, and `docs/dsg-format.md` says it.

### 3. One base for every panel

Nothing new to see. Today there are three systems: the fixed panels (`shell/panels.rs`), the
floating ones (`shell/pieces.rs`, `PanelKind`, `PanelPlace`) and the lists of clear and focus.

- Extend `pieces`, do not start a fourth. Pages, Layers, Properties, Timeline, States and
  Interactions become panels like the others.
- A **group** is one or more tabs, the one shown, its size and whether it is folded. An
  **arrangement** is the groups at the left, right and bottom, those that float, and the size
  of each side.
- There is an arrangement for each pair of interface (at hand, clear, focus) and mode
  (design, animate, prototype). They are preferences of the person, not of the document.
- What is in the preferences today (`open_panels`, `panels`) is read into it. A panel that is
  missing or repeated in a damaged file goes back to its place.

Finished when: the app looks and works as before in the nine combinations, and old
preferences keep their open panels and sizes.

### 4. At hand: move, join and resize

Pages 1, 3, 6 and 7.

- A tab carries its panel; the empty part of the heading carries the whole group. It starts
  after `CARRY` (4 px); less is a click, that shows the tab.
- While it is carried, the place where it would stay lights up with its name:

| Pointer over | Where it goes | Name |
| --- | --- | --- |
| The heading of a group | Its last tab, shown | Juntar en pestañas |
| The upper or lower half of a group | Its own group, over or under it | Encima / Debajo |
| Within 40 px of a side with nothing | Alone at that side | Acoplar |
| The canvas | Floating, where it is let go | none |

- At the bottom the halves are left and right. `Esc` while carrying puts it back.
- The edges between groups and of each side are dragged; a double click gives back the usual
  size. The canvas never has less than `MIN_CANVAS` and `ABOVE_TIMELINE`.
- A side without panels disappears and the canvas takes its room; the design stays centered
  in what is left, moving with the panel and not jumping.
- A closed panel comes back, from the menu that opens panels, to where it was.
- A window narrower than `NARROW_BREAKPOINT` keeps its own layout and does not change what is
  saved.

Finished when: what pages 3, 6 and 7 do can be repeated in the app, step by step, with the
same result, also with the keyboard from the menu of the tab.

### 5. Saved arrangements

Page 1, `Guardar disposiciones`, and the end of page 3.

- They open from the button of the header that chooses the interface today
  (`interface_chooser`), in its place.
- First the four that come with the app (A mano, A la derecha, Despejado, Foco) and then
  «Mías». Each small drawing is made from the real arrangement.
- Changes are kept on their own, without saving. The save button gives the current one a
  name, «Mía 1», «Mía 2». It keeps the interface and the arrangement of the current mode.
- Choosing one changes the interface and the arrangement of this mode only.
- The other button puts back the usual one of this interface and mode, and can be undone from
  the notice that says it.
- Renaming and deleting are in the right-click menu of each one, as in the pages.

Finished when: after closing and opening, each mode has its own, and one press always gives
back a tidy window.

### 6. Clear: join and fold

Page 4.

- A floating panel is resized by its corner.
- Within 40 px over or under another one, the place lights up («Pegar debajo», «Pegar
  encima»). Joined panels share the width and the left side, with `GAP` between them, and
  move and resize together. Carrying one by its tab separates it.
- A double click on a tab folds the group to its heading, and another one unfolds it. Those
  under it go up and down with it, and the last one takes the room there is.
- None ends outside the window, also when it gets smaller.

Finished when: page 4 can be repeated in the app.

### 7. Focus

Page 5. Try focus in the app first: the flight, the dimming, the notes with their lines, the
pieces beside, the path and `Esc` already exist in `shell/focus_view.rs` and stay the same.

- New: a button at the left, as that of the properties at the right, opens the tree,
  floating. No panel comes out of the edges of the window by itself.
- Choosing a layer in the tree flies to it and the tree stays open, with that row in view.
- Panels are joined as in clear. The piece and its notes are centered in the room that the
  panels leave, and move there when one opens, closes or changes side.
- `Esc` goes out one step and leaves the panels as they are.
- To fix with it: with many pieces beside, their strip covers the lower part of the
  properties. The strip must take only the room between the panels.

Finished when: page 5 can be repeated in the app, and no note, strip or panel covers another
at 1440 x 900 and at 1000 x 700.

## Not decided

Ask the owner before doing any of these: a panel in another window, sharing arrangements
between computers, and panels made by plugins.
