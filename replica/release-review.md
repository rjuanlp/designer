# Release review

Review of 2026-12-21 against [the release procedure](../docs/releases.md).
Nothing new was published, tagged or uploaded. Verdict: **not releasable yet.**
State of `main` with packages 2–5 merged on 2026-12-21. An earlier preview,
`v0.1.0-preview.1` (package 1), is already public.

| # | Check | State |
| --- | --- | --- |
| 1 | Graphics gate and vertical slice; `.dsg` schema frozen | Partial. The slice works in the app. DPI change, device loss and hybrid-GPU checks are open (ROADMAP item 1). Schema 7 is not frozen: the user has not confirmed a real-input check of every part of packages 2–4. |
| 2 | `verify.ps1 -Gpu` on a clean checkout | Done 2026-12-21 on a fresh clone of `6083456`: exit 0, 227 tests including the GPU ones, and the composited probe (6.94 ms mean over 300 frames, RTX 4050 Laptop). Repeat on the release commit. Hosted CI passed on `5d1b53b` (before packages 2–5). |
| 3 | Benchmark on the release build | Done and recorded ([benchmark](../docs/benchmark.md)) on one machine (RTX 4050 Laptop). After the interface fixes: 7 ms mean interval up to 1,000 layers (144 Hz display), 19 ms at 5,000 and 34 ms at 10,000, limited by canvas scene encoding. Other GPUs (integrated, older discrete) not measured; large-scene limits must be stated in the release notes. |
| 4 | MCP examples checked against the release `designer-mcp.exe` | Done 2026-12-21 with a stdio client against the release GUI (`--connect`): a shop page with 6 images, 74 layers and 22 prototype states built in two transactions; stale revision rejected; undo/redo; `save_as`; locked file refused by a headless `--open`; copy reopened intact; `render_snapshot`. It found that preview events did not reach ancestor layers (fixed). Client configuration snippets were not loaded in Codex or Claude Code. |
| 5 | Dependency and asset audit | Partial. `scripts/package.ps1` inventories the 503 crates linked into the two executables and copies their license texts; 22 crates publish none and get the standard MIT/Apache-2.0 text with their authors. Licenses found: permissive only (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0, CC0, Unlicense, BSL-1.0, CDLA-Permissive-2.0, 0BSD). The notices state how Google Fonts are downloaded, embedded and licensed. Not done: a human read of the generated inventory and of the Unicode-3.0 and CDLA terms. |
| 6 | Fork configuration tested | Done 2026-12-21: a clone renamed to "Trazo" by editing only the four constants in `identity.rs` ran beside Designer with its own title, data directory and MCP pipe. Crate and executable names were not renamed. |
| 7 | Private security reporting | Open: the repository is public; whether private reporting is enabled was not checked. |
| 8 | Changelog and release notes | Partial. `CHANGELOG.md` covers packages 2–5 under Unreleased. No release notes. |

Other blockers known from the handoff: drag reordering inside auto layout;
screen-reader speech (Narrator/NVDA) unvalidated; real-input check of packages
2–4 pending; the canvas needs about 4 s after launch to compile its shaders
(the interface is usable meanwhile).

Packaging: `scripts/package.ps1` exists and its syntax and license inventory
logic were checked; it has not been run (no package has been produced).
The release `designer.exe` is built as a GUI program (no console).
