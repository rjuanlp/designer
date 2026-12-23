# Vendored third-party source

## vello_shaders and vello_encoding

- Upstream: both 0.12.0 as published on crates.io (checksums
  `8af58dc04b4e7b87a9688fa12443a49d5916814fe78fa64d93f5b2d3f3e5bcac` and
  `eca1013292b6e92b218ccf93b90b940dda36c87d1aba6b8f6e7d5f7839c45268`).
- License: Apache-2.0 or MIT, both retained in each directory.
- Wired in through `[patch.crates-io]` in the workspace `Cargo.toml` and excluded
  from the workspace.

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
