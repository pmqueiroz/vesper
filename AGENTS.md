# Agent Instructions

## .refs — feature & architecture notes

Working references for how this project is built. Code is the truth; these
explain the *why* and the gotchas.

- [conventions.md](./.refs/conventions.md) — authoring rules: **no comments in
  code** (docs go in `.refs/`), reusable-component discipline. Read first.
- [architecture.md](./.refs/architecture.md) — crate layout, wire format,
  shared-memory rings, audio backends per OS, macOS driver, bridge threading,
  settings, discovery/pairing, engine, known gaps.
- [tray.md](./.refs/tray.md) — tray menu model, per-OS tray implementations
  (Win32, Objective-C runtime, StatusNotifierItem over libdbus), autostart.
- [brand.md](./.refs/brand.md) — brand assets: where icons, README header
  and social image live, `.ico`/`.icns` packing, the Windows exe icon
  resource written by `build.rs`.
- [ci-cd.md](./.refs/ci-cd.md) — CI/CD pipeline: lint/cross-check gate,
  3-OS test matrix, macOS driver artifact, what's not set up yet.
- [incidents/](./.refs/incidents/README.md) — postmortems + standing rules;
  **read before any migration or destructive op**.

Add more `.refs/` files as the project grows a subsystem worth explaining
(e.g. `observability.md`, `economy.md`, `legal.md`) — one file per concern,
linked from this list.

## Operating Protocol

*The Self-Maintaining Loop:* If you create a new feature, make changes to an
existing one, or modify app lifecycle process, *your final task before
completing the job is to update the corresponding markdown file in the
`.refs/` directory*. The documentation must perfectly reflect the code in the
app. Before writing or updating any ref, read and follow the `ref-write`
skill (`.agents/skills/ref-write/SKILL.md`).

# Agent Skills
Custom skills and operational workflows are stored in `.agents/skills/`.
When handling tasks matching the definitions inside `.agents/skills/<skill-name>/SKILL.md`, read the corresponding skill file and adhere to its instructions.

CLAUDE Only: Everytime loading the skills create a mirror in .claude/skills with each skill pointing to the original one. Also add a .gitignore file inside .claude/skills with "*"
