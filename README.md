# Designer

An independent, MIT-licensed native design and animation editor written in
Rust for Windows. Vello renders the vector canvas and the interface on the GPU,
through an interface engine of its own (`crates/designer-ui`). Documents are local **`.dsg`** files. The interface is in
Spanish or English.

![Designing a music application: a desktop screen and three phones on the canvas](docs/images/design.png)

| | |
| --- | --- |
| ![The timeline with the keys of a player that comes in](docs/images/animate.png)<br>**Animate** with keyframes and curves | ![A button with its interactions and the states of the screen](docs/images/prototype.png)<br>**Prototype** with states and transitions |
| ![The canvas with the panels out of the way](docs/images/focus.png)<br>**Focus**: only the design and what you point at | ![Floating panels over a light canvas](docs/images/clear-light.png)<br>**Clear**, in a light theme |

![The sheets of a PDF, one for each frame, ready to put in order](docs/images/export-pdf.png)

## Project status

**Alpha. Builds are available** on the
[releases page](https://github.com/rjuanlp/designer/releases). What the alpha
saves will open in every later version; keep copies of anything you care about.

What works today:

- **Drawing:** frames, rectangles, ellipses, pen paths with editable anchors
  and handles, strokes, linear, radial, angular and custom gradients, shadows
  and blurs, turning, aligning and spacing several layers, zoom and pan, undo and redo.
  The layers are found by their name or by their kind, and marked with colors.
- **Text and images:** system fonts, optional online catalogs, Google Fonts and
  Fontsource, whose fonts are embedded in the document, and PNG/JPEG images.
- **Layout:** pages, auto layout and resize constraints.
- **Components:** main components, variants, instances with overrides, and
  local color and text styles. They belong to one document; there is no shared
  library.
- **Animation:** a keyframe timeline with editable curves for position, size, turn,
  fills, strokes, corners and effects; routes that bend; path morphing
  between matching shapes; and nested sequences.
- **Interaction:** hover and click states with animated transitions, also of
  colors and effects, live on the canvas.
- **Files:** save, open, recovery after an unexpected exit, and import of
  Figma `.fig` files, or structured JSON, with a report of what was lost.
- **Export:** PNG and SVG of a page or a layer; PDF with a sheet for each frame, in
  the order you want; and animations as MP4 (Windows only), GIF, APNG or single
  PNG frames.
- **Interface:** three modes (design, animate, prototype); three arrangements
  (at hand, clear and focus); panels you move, join in tabs and resize, in arrangements you can save; a quick wheel and a bar beside the
  selection; and eighteen color themes, each light and dark.
- **Agents:** an [MCP server](docs/mcp.md) that edits the open document or a
  file with the same undoable operations as the interface.

Known limitations:

- Layers turn only around their center, and cannot be mirrored or slanted. Inside
  auto layout they are reordered in the layers panel, not on the canvas.
- Only fills take gradients.
  The color palette's areas are not exposed to screen readers.
- The interface creates interactions from the initial state only. Longer chains need MCP.
- Performance has been measured on one machine only (RTX 4050 Laptop); see the
  [benchmark](docs/benchmark.md). Integrated, hybrid and other vendors' GPUs
  are untested, and so are changes of display scale while running.
- Screen-reader speech has not been validated.
- The executables are not signed, so Windows shows a warning.

The [feature matrix](replica/features.csv) and the
[build log](replica/build-log.md) record what was checked and how.

## Requirements

64-bit Windows 10 (1703 or later) or Windows 11 and a DirectX 12 graphics card.
Development and testing have only been done on Windows 11.

## Documentation

- [Build, run and keyboard shortcuts](docs/build.md)
- [Roadmap](ROADMAP.md) and [changelog](CHANGELOG.md)
- [Agent integration (MCP)](docs/mcp.md)
- [Migration from Figma](docs/figma-migration.md)
- [Document format](docs/dsg-format.md): [text and images](docs/text-images-format.md),
  [layout](docs/layout-format.md), [components and styles](docs/components-format.md)
- [Architecture](replica/architecture.md) and [interface engine](docs/interface-engine.md)
- [Benchmark](docs/benchmark.md)
- [Release procedure](docs/releases.md)
- [Forking and maintaining a derivative](docs/forking.md)
- [Contributing](CONTRIBUTING.md) and [security](SECURITY.md)
- [Third-party notices](THIRD_PARTY_NOTICES.md)

## Scope

There is no developer mode, code generation, cloud collaboration or writing of `.fig` files in scope. The application works offline;
it uses the network only when you browse or pick a font of the online catalog, or
import a file with fonts you do not have.

Designer is independent of Figma and is not endorsed by it. Original project
code and documentation are [MIT licensed](LICENSE). Dependencies retain their
own licenses.
