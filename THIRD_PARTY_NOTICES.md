# Third-party notices

Original Designer code and documentation use MIT. Dependencies remain under their
own terms; Designer's license does not relicense them.

Direct graphics dependencies:
- winit 0.30 — Apache-2.0; https://github.com/rust-windowing/winit
- wgpu 30 — Apache-2.0 OR MIT; https://github.com/gfx-rs/wgpu
- Parley 0.13 — Apache-2.0 OR MIT; https://github.com/linebender/parley
- Taffy 0.9 — MIT; https://github.com/DioxusLabs/taffy
- AccessKit — Apache-2.0 OR MIT; https://github.com/AccessKit/accesskit
- GPUI 0.2.2, only when built with the `gpui-engine` feature — Apache-2.0;
  https://github.com/zed-industries/zed
- Vello 0.12.0 — Apache-2.0 OR MIT; https://github.com/linebender/vello;
  `vello_shaders` and `vello_encoding` are modified, see `vendor/README.md`
- krilla 0.8.2, which writes the PDF files — Apache-2.0 OR MIT;
  https://github.com/LaurenzV/krilla

Before distributing a binary, generate the complete dependency inventory from
Cargo.lock, verify licenses of transitive dependencies and embedded fonts/assets,
and include the required license texts and notices in the package. This initial
list is not a completed binary-distribution audit.

## Fonts

Designer ships no font files. Its interface uses fonts installed with Windows.

When the user picks a family from an online catalog, Designer downloads its
files from Google Fonts (`fonts.gstatic.com`) or Fontsource
(`cdn.jsdelivr.net/fontsource`), keeps them in the per-user data
directory and embeds them in the `.dsg` documents that use the family. Those
fonts belong to their authors and keep their own licenses, mostly the SIL Open
Font License 1.1 and in some cases Apache-2.0, MIT or the Ubuntu Font License; the
family's page on https://fonts.google.com or https://fontsource.org states which one applies. Designer
does not record or display that license. Whoever distributes a document with
embedded fonts is redistributing them and must meet its terms.

## Vendored source

A patched copy of GPUI 0.2.2 is vendored in `vendor/gpui` under its original
Apache-2.0 license (`vendor/gpui/LICENSE-APACHE`). `vendor/README.md` identifies
the upstream source and lists every local modification; changed regions are
marked `DESIGNER PATCH` in the source.
