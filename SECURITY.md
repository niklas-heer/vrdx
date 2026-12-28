# Security

Only the latest release receives fixes.

Please do not describe a security problem in a public issue. If this repository offers
**Security → Report a vulnerability**, use it. Otherwise, open an issue that only asks for a
private contact and leave out the details.

vrdx reads and writes records in the folder you choose. `vrdx init` also writes `AGENTS.md`,
`.agents/skills/vrdx/` and `.claude/skills/vrdx` in the current project. `vrdx dashboard` serves them on
`127.0.0.1` only and accepts no changes. A report is most useful when it includes the version
(`vrdx --version`), the steps to reproduce the problem and what an attacker could gain.
