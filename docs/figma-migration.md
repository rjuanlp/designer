# Migrating a Figma design with an AI agent

Designer can import the supported subset of a local structured Figma JSON
export from the Import screen or through the `import_figma_json` MCP tool.
Import is not lossless; review the report before relying on the result.

Designer reads a local structured export, not binary .fig files. If you only
have a .fig file, first open it in Figma with an authorized account.

## Source preparation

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
bounds, the first visible solid fill and stroke with its alignment and sides,
the page color, auto layout, constraints, components, variants, instances with
overrides, and local styles. It warns about missing drawings and pictures,
gradient fills, effects, per-character text styles, underlines, automatic case,
dashes, uneven corners or borders, rotation and wrapping auto layout; missing or
unrepresentable values are normalized and reported. Oversized names and
text are truncated with a warning. Preserve editable hierarchy; never silently
flatten an entire design to an image.

Compare representative frames at the same viewport. Check text metrics, layout,
clipping, gradients, images and component overrides. Report all unsupported
features. Save as .dsg, reopen, then verify the tree and rendered output.

Do not claim imported animation compatibility. Designer animations are authored
inside Designer and do not imply round-trip compatibility with Figma.

## Completion evidence

A successful migration includes the resulting .dsg, mapping/loss report, reopened
document validation and before/after screenshots. This importer is a migration starting point, not a round-trip Figma bridge.
Binary `.fig` files, gradients, font files, effects, rotation and animation are
not imported.

## What changes on the way

- **Everything stays where Figma has it**, also after editing. A border that
  takes space in an auto layout becomes padding. A frame whose size cannot be
  followed gets a fixed one, and a layout with other rules, such as wrapping, is
  left out; both are in the report.
- **Rotated layers** stay straight, with their own size and the same center.
- **A picture in a frame** becomes its first layer.
- **Fonts that are not installed** are not in the report. The text keeps its
  font name and box but is drawn with another font until you add it.
