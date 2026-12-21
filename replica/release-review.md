# Release review

Review of 2026-12-21 against [the release procedure](../docs/releases.md).
Nothing was published, tagged or uploaded. Verdict: **not releasable yet.**
State of `codex/layout-components` (packages 2–5, unmerged), not of `main`.

| # | Check | State |
| --- | --- | --- |
| 1 | Graphics gate and vertical slice; `.dsg` schema frozen | Partial. The slice works in the app. DPI change, device loss and hybrid-GPU checks are open (ROADMAP item 1). Schema 7 is not frozen: packages 2–4 are unmerged and await the user's real-input check. |
| 2 | `verify.ps1 -Gpu` on a clean checkout | Open. `verify.ps1` (without `-Gpu`) is green on this branch on the development machine; `-Gpu` and a clean-checkout run are pending. Hosted CI (`.github/workflows/ci.yml`) has never run: there is no published repository with Actions. |
| 3 | Benchmark on the release build | Done and recorded ([benchmark](../docs/benchmark.md)) on one machine (RTX 4050 Laptop). After the interface fixes: 7 ms mean interval up to 1,000 layers (144 Hz display), 19 ms at 5,000 and 34 ms at 10,000, limited by canvas scene encoding. Other GPUs (integrated, older discrete) not measured; large-scene limits must be stated in the release notes. |
| 4 | MCP examples checked against the release `designer-mcp.exe` | Done 2026-12-21 with a stdio client against the release GUI (`--connect`): a shop page with 6 images, 74 layers and 22 prototype states built in two transactions; stale revision rejected; undo/redo; `save_as`; locked file refused by a headless `--open`; copy reopened intact; `render_snapshot`. It found that preview events did not reach ancestor layers (fixed). Client configuration snippets were not loaded in Codex or Claude Code. |
| 5 | Dependency and asset audit | Partial. `scripts/package.ps1` inventories the 503 crates linked into the two executables and copies their license texts; 22 crates publish none and get the standard MIT/Apache-2.0 text with their authors. Licenses found: permissive only (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0, CC0, Unlicense, BSL-1.0, CDLA-Permissive-2.0, 0BSD). Not done: a human read of the generated inventory and of Unicode-3.0/CDLA terms; Google Fonts are downloaded at run time under their own licenses (OFL/Apache) and embedded in user documents, which the notices should state. |
| 6 | Fork configuration tested | Open. [Forking](../docs/forking.md) now lists every identity point; no renamed build has been run side by side with Designer. |
| 7 | Private security reporting | Open: needs the published repository. |
| 8 | Changelog and release notes | Partial. `CHANGELOG.md` has an Unreleased section; it does not yet describe packages 2–5. No release notes. |

Other blockers known from the handoff: toggles inside inspector field rows
have no tooltip; `[ERROR] RefCell already borrowed` and an empty first frame
at start; drag reordering inside auto layout; screen-reader speech
(Narrator/NVDA) unvalidated; real-input check of packages 2–4 pending; visual
polish pass ("todo se ve muy plano") pending.

Packaging: `scripts/package.ps1` exists and its syntax and license inventory
logic were checked; it has not been run (no package has been produced).
The release `designer.exe` is built as a GUI program (no console).
