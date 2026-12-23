# Migrating a Figma design with an AI agent

Designer can import the supported subset of a Figma file from the Import screen,
by dropping it on the canvas, or through the `import_figma_json` MCP tool.
Import is not lossless; review the report before relying on the result.

## With a `.fig` file

In Figma, choose File > Save local copy, and pick that file. It needs no token,
script or folder: pictures come inside. Figma does not document this format and
may change it. Designer reads the description of the format that each file
carries, so most changes do not matter, but one may stop a file from opening;
the JSON below stays as the other way. FigJam and Slides files are not read.

## With structured JSON

1. Confirm you have permission to export the design and its assets.
2. Export the document JSON through Figma's supported tools. Keep node IDs,
   hierarchy, text styling, layout and component references in the source;
   the importer maps IDs and preserves only the features listed below.
   See https://developers.figma.com/docs/rest-api/file-endpoints/. Ask for
   `geometry=paths`: without it the file does not have the drawing of vectors.
3. Put the pictures in a folder beside the JSON, called like it with `-images`
   at the end (`kit.json`, `kit-images`) or just `images`. Name each PNG or JPEG
   after its `imageRef`. The image fills endpoint of the REST API gives a
   temporary address for each reference; Designer does not download them.
4. Record missing fonts, external components and unsupported effects. Never put
   access tokens in the migration bundle or Git history.
5. Preserve an original source snapshot and reference images for visual comparison.

## Agent handoff instructions

Give the agent the prepared document, assets and reference views. Require it to
inspect the destination's actual MCP tool catalogue before calling any tools.
Import as a new document and examine its loss report before continuing. The
importer supports frames, groups, rectangles, ellipses, text with its layer
style, vectors, lines and combined shapes, pictures, corner radii, clipping,
bounds, the first visible solid or gradient fill, the first visible solid stroke with its alignment and sides,
the page color, auto layout, constraints, components, variants, instances with
overrides, local styles, and shadows and blurs. It warns about missing drawings and pictures,
gradients that can only be approximated, effects other than shadows and blurs, per-character text styles, underlines, automatic case,
dashes, uneven corners or borders, mirrored or slanted layers and wrapping auto layout; missing or
unrepresentable values are normalized and reported. Oversized names and
text are truncated with a warning. Interactions are not imported and are reported.
Each warning has a `kind` (`rotation`, `prototype`, `picture`, `shape`, `fill`,
`stroke`, `effect`, `blend`, `mask`, `corner`, `text`, `layout`, `component` or
`data`; `rotation` is for what is mirrored or slanted), the `node` it is about when there is one, its `source_path` and a `detail`.
Preserve editable hierarchy; never silently
flatten an entire design to an image.

Compare representative frames at the same viewport. Check text metrics, layout,
clipping, gradients, images and component overrides. Report all unsupported
features. Save as .dsg, reopen, then verify the tree and rendered output.

Do not claim imported animation compatibility. Designer animations are authored
inside Designer and do not imply round-trip compatibility with Figma.

## Completion evidence

A successful migration includes the resulting .dsg, mapping/loss report, reopened
document validation and before/after screenshots. This importer is a migration starting point, not a round-trip Figma bridge.
Animation is not imported. Turned layers keep their angle; slanted rectangles,
ellipses and vectors keep their look because their outline is imported.

## What changes on the way

- **Everything stays where Figma has it**, also after editing. A border that
  takes space in an auto layout becomes padding. A frame whose size cannot be
  followed gets a fixed one, and a layout with other rules, such as wrapping, is
  left out; both are in the report.
- **Mirrored layers** are not mirrored, but the shapes that come as an outline are.
- **Turned layers from JSON** without `size` (exported without `geometry=paths`)
  get it from the box around them. Near 45° that is not possible, and they stay
  straight with a warning.
- **A picture in a frame** becomes its first layer.
- **Fonts that are not installed** are looked for by name in Google Fonts and
  Fontsource when the document opens, and those found, up to 64 MiB, are kept in
  it. Only the names are sent. The others are named at the top of the window: the text
  keeps its font name and box but is drawn with another font until you add it. The
  MCP server without a window does not look for them.
