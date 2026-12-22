# Security policy

Designer is pre-alpha and has no supported production release. Do not treat
untrusted files as safe simply because they have a .dsg extension.

Report vulnerabilities privately with
[Report a vulnerability](https://github.com/rjuanlp/designer/security/advisories/new)
in the Security tab of the repository. Do not publish exploit details in an
issue. Include the affected revision, a minimal reproduction and the impact,
without credentials or private files.

Maintain bounded archive decoding, path validation, asset size limits, version
validation and current-user-only local IPC. MCP must never provide arbitrary
shell execution. No fixed response time is promised at this stage.
