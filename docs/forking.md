# Maintaining a fork

## Start

Fork the public repository when published, clone your fork, then follow
[build instructions](build.md). Read the [current status](../replica/features.csv)
before assuming features exist. MIT permits modification and redistribution;
keep copyright/license notices and all applicable third-party notices.

## Identity checklist

A renamed build must not share storage, the live session pipe or a window
title with Designer, so both can be installed side by side. Everything that
identifies the application at run time lives in
`crates/designer-engine/src/identity.rs`; the rest of the code reads it from
there.

| What | Where | Designer value | Change it? |
| --- | --- | --- | --- |
| Display name (window title) | `identity::DISPLAY_NAME` | `Designer` | Yes |
| Per-user data directory under `%APPDATA%` (preferences, recovery, font cache) | `identity::DATA_DIRECTORY` | `Designer` | Yes |
| Data directory override for tests and portable use | `identity::DATA_DIR_VARIABLE` | `DESIGNER_DATA_DIR` | Yes, to `<YOURAPP>_DATA_DIR` |
| Live MCP session pipe | `identity::PIPE_PREFIX` (`session_pipe()` adds `-v1`) | `\\.\pipe\designer-session` | Yes |
| Recovery folder inside the data directory | `identity::RECOVERY_DIRECTORY` | `recovery` | No (already under the data directory) |
| HTTP user agent of the font catalog, MCP server instructions, connection messages | taken from `identity::DISPLAY_NAME` | `Designer` | Follows the display name |
| Executable and crate names | `[package] name` of `crates/designer` and `crates/designer-mcp` | `designer`, `designer-mcp` | Optional; also update `scripts/package.ps1` (`$binaries`, package name) and the client commands shown in Preferences (`AGENT_CONNECT_COMMAND`, `AGENT_OPEN_COMMAND` in `strings.rs`) |
| Package file name | `scripts/package.ps1` | `designer-<version>-windows-x64.zip` | Yes |
| Interface texts | `crates/designer/src/strings.rs` (`APP_NAME` comes from `DISPLAY_NAME`) | Spanish strings | As needed |
| Logo and application icon | `crates/designer/assets/logo.svg` and `logo-small.svg` (up to 24 px); then `cargo run -p designer --example app_icon` rewrites `logo.ico` | Designer's logo | Yes |
| Interface icons | `crates/designer/src/icons.rs` (drawn in code) | Original | As needed |

Not part of the identity, keep them unless you break compatibility:

- `.dsg` files: extension `dsg` and manifest `format` `designer-dsg`
  (`crates/designer-engine/src/dsg.rs`). Keep both while your files stay
  readable by Designer. If you change the meaning of existing data, change
  `format` to your own value instead of reusing a schema number; see
  [the format](dsg-format.md).
- Document locks: `<file>.dsg.lock` next to the document. Keeping the same
  name is what stops Designer and your fork from editing one file at the same
  time.

To check coexistence after renaming: start Designer and your build at the
same time, confirm each window title, confirm that each has its own data
directory (`%APPDATA%\<name>`) and that the MCP live session of each
(`Preferencias` shows the pipe name) answers only for its own window.

## Extensions to the format

Namespace extension metadata; version any incompatible semantics explicitly.
Preserve unknown supported extension data when feasible, and reject versions
you cannot interpret instead of corrupting documents.

## Upstream synchronization

Add the original repository as an upstream remote and fetch it. Integrate on a
branch, inspect changes, run all checks, then merge into your release branch.
Keep local changes small and record architectural divergence. For a GPUI patch,
record its exact upstream revision, license, patch series and interop tests
(see `vendor/README.md`). Revalidate resource synchronization after every
graphics dependency update with `scripts\verify.ps1 -Gpu`.

## Releases

Build from a clean checkout with the pinned toolchain and Cargo.lock. Run
`scripts\verify.ps1 -Gpu`, the [benchmark](benchmark.md) on the hardware you
claim to support, then `scripts\package.ps1`, which gathers license texts and
checksums (see [release procedure](releases.md)). A fork's releases use its
own repository and credentials; PR checks must work without secrets. Never
imply upstream endorsement.

See [contribution guidelines](../CONTRIBUTING.md) to submit improvements upstream.
