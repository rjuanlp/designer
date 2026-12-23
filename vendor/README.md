# Vendored third-party source

## gpui

- Upstream: GPUI 0.2.2 as published on crates.io
  (checksum `979b45cfa6ec723b6f42330915a1b3769b930d02b2d505f9697f8ca602bee707`).
  Its `.cargo_vcs_info.json` reports Zed revision
  `69e2130295c2649963eb639fc70b4f2ee8ea1624` with `dirty: true`, so the crates.io
  checksum, not the Git revision alone, identifies the source.
- License: Apache-2.0, retained in `gpui/LICENSE-APACHE`. Designer's MIT license
  does not apply to this directory.
- Wired in through `[patch.crates-io]` in the workspace `Cargo.toml` and excluded
  from the workspace, so Designer's lints and formatting checks do not treat it
  as project code.

### Local modifications

1. **Removed** `examples/` (about 4.8 MB of sample assets) and the matching
   `[[example]]` entries in `Cargo.toml`. No library code depends on them.
2. **Windows external texture compositing.** Upstream 0.2.2 accepts surface
   primitives on Windows but draws nothing for them. The patch adds:
   - `ExternalTexture` and `ExternalFencePoint` in `src/scene.rs`;
   - `Window::paint_external_texture` in `src/window.rs`;
   - `src/platform/windows/external_texture.rs`, which opens shared textures
     and fences on the window's Direct3D 11 device and caches them;
   - an implementation of `draw_surfaces` in
     `src/platform/windows/directx_renderer.rs` that samples the texture with
     the existing polychrome sprite pipeline.

3. **Accessibility.** `Window::init_accessibility` and
   `Window::update_accessibility_tree` connect an AccessKit adapter to the
   Windows window (`src/window.rs`, `src/platform.rs`,
   `src/platform/windows/{window,events}.rs`). Drawing is suspended while the
   adapter starts, because UI Automation pumps window messages and a nested
   `WM_PAINT` would find the app borrowed.

4. **Ellipsis.** `src/elements/text.rs` measures truncated text again when the
   width it is given changes; upstream kept the first measurement, which cut
   names in rows with other controls without their ellipsis. Each measurement
   starts from a copy of the text runs, since truncating shortens them.

The texture changes and later fixes are marked with a `DESIGNER PATCH` comment.
`gpui-0.2.2-designer.patch` is the same change as a unified diff against the
pristine crate, excluding item 1.

### Updating

1. Unpack the new upstream crate over `vendor/gpui` and remove `examples/` and
   its manifest entries again.
2. Apply `gpui-0.2.2-designer.patch`, resolve conflicts, and regenerate the
   patch file with `diff -ruN` against the pristine crate.
3. Update the version, checksum and revision above and in
   `THIRD_PARTY_NOTICES.md`.
4. Run `./scripts/verify.ps1 -Gpu` on hardware and the manual checks in
   `docs/gpu-interop.md`.

Remove this directory once upstream GPUI can composite a GPU texture on Windows.

## vello_shaders and vello_encoding

- Upstream: both 0.12.0 as published on crates.io (checksums
  `8af58dc04b4e7b87a9688fa12443a49d5916814fe78fa64d93f5b2d3f3e5bcac` and
  `eca1013292b6e92b218ccf93b90b940dda36c87d1aba6b8f6e7d5f7839c45268`).
- License: Apache-2.0 or MIT, both retained in each directory.
- Wired in and excluded from the workspace as GPUI is.

### Local modifications

Marked `DESIGNER PATCH`; everything else is the published source.

1. `vello_shaders`, `shader/flatten.wgsl` and `src/cpu/flatten.rs`: curves are
   cut in lines that are at most 0.05 pixels away from them, instead of 0.25.
   The edge of a circle was wrong by about 30 levels of 255, and is now by 6.
2. `vello_encoding`, `src/config.rs`: the buffers of lines and segments are twice
   as large for scenes with more than about 700,000 segments. When they are full
   Vello draws the whole scene blank.

To update, copy the new crates and make these changes again; then run
`./scripts/verify.ps1 -Gpu`. Remove them once upstream lets both be chosen.
