# Release procedure

Only previews have been published
([releases](https://github.com/rjuanlp/designer/releases)). This page is the procedure and the checklist;
[the release review](../replica/release-review.md) records where the project
stands against it.

## Package

`scripts\package.ps1` builds the release executables and writes
`target\package\designer-<version>-windows-x64.zip` and its `.sha256`. The zip
contains:

- `designer.exe` (built without a console window) and `designer-mcp.exe` (a
  console program: MCP clients talk to it over stdio). The script checks the
  PE subsystem of both.
- `LICENSE`, `README.md`, `CHANGELOG.md`, `SECURITY.md`,
  `THIRD_PARTY_NOTICES.md`, and `LEEME.txt` with instructions for testers.
- `THIRD_PARTY_LICENSES.md`: every crate linked into either executable, from
  `Cargo.lock`, with its license and where its text is; `licenses/<crate>-<version>/`
  holds the license files from the crate's own source. Crates that publish no
  license file get a generated notice naming their authors and the standard
  MIT, Apache-2.0 or BSL-1.0 texts in `licenses/common`. The script stops if any other
  crate has no text.
- `licenses/gpui-patch-README.md`: the vendored GPUI patch and its upstream,
  only if the application was built with GPUI.
- `VERSION.txt`: version, commit, whether the tree had uncommitted changes,
  compiler and build time.
- `SHA256SUMS.txt` for every file in the package.

The build remaps source paths, and the script stops if an executable still
contains the builder's user folder. The version comes from `Cargo.toml`.

The script refuses a dirty working tree unless `-AllowDirty` is given. It
publishes, uploads and tags nothing.

## Previews

A preview (`v<version>-preview.N`, marked as a pre-release) does not need the
whole checklist below. It needs `verify.ps1` green on the released commit, a
package from `package.ps1` whose executables were started, and notes under
`docs/release-notes/` that state the open limitations.

## Checklist before a release

1. Graphics gate and vertical slice complete; `.dsg` schema frozen.
2. `scripts\verify.ps1 -Gpu` green on a clean checkout.
3. [Benchmark](benchmark.md) run on the release build, results recorded with
   adapter and driver. Publish the measured distributions, never an
   unqualified "60 FPS".
4. MCP examples in [mcp.md](mcp.md) checked against the release
   `designer-mcp.exe`.
5. Dependency and asset audit: read `THIRD_PARTY_LICENSES.md` of the package;
   embedded or downloaded fonts and images reviewed.
6. A fork configuration tested ([forking](forking.md)).
7. Private security reporting enabled ([SECURITY.md](../SECURITY.md)).
8. `CHANGELOG.md` and honest release notes; known limitations listed.

Keep GPU tests separate from hosted CI. Do not publish empty binaries or a
probe as the finished application.
