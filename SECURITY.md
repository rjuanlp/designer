# Security policy

Designer is pre-alpha and has no supported production release. Do not treat
untrusted files as safe simply because they have a .dsg extension.

Private vulnerability reporting is not enabled in the repository yet. Until it
is, do not publish exploit details: open an issue that only asks for a private
contact. Then include the affected revision, a minimal reproduction and the
impact, without credentials or private files.

Maintain bounded archive decoding, path validation, asset size limits, version
validation and current-user-only local IPC. MCP must never provide arbitrary
shell execution. No fixed response time is promised at this stage.
