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
   See https://developers.figma.com/docs/rest-api/file-endpoints/.
3. Preserve referenced image assets locally for manual rebuilding. The
   importer does not bring image fills across.
4. Record missing fonts, external components and unsupported effects. Never put
   access tokens in the migration bundle or Git history.
5. Preserve an original source snapshot and reference images for visual comparison.

## Agent handoff instructions

Give the agent the prepared document, assets and reference views. Require it to
inspect the destination's actual MCP tool catalogue before calling any tools.
Import as a new document and examine its loss report before continuing. The
importer supports frames, groups, rectangles, ellipses, text with its layer
style, clipping, bounds, the first visible solid fill and stroke, auto layout,
constraints, components, variants, instances with overrides, and local styles.
Vector shapes become empty groups. It warns about unsupported geometry, image
and gradient fills, effects, per-character text styles, rotation and wrapping
auto layout; missing or unrepresentable values are normalized and reported. Oversized names and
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
Binary `.fig` files, vector paths, gradients, images, font files, effects and
animation are not imported.

## Known problems

Found on 2026-12-22 with a real shop design of 2,938 layers (see the
[build log](../replica/build-log.md)):

- **The first edit moves layers.** Frames with wrapping auto layout become one
  row, and instances whose inner layers have their own size go back to the size
  in the component. The imported file looks right until then.
- **Not in the report:** corner radii of frames, components and instances;
  borders on some sides only, which are drawn on all four; text underlines; the
  page color; and fonts that are not installed.

