# Completion Specifications (JSON v1)

> [Versión en español](../es/completion-specs.md)

SourisTerminal supports extensible, pure-data JSON v1 completion specifications loaded from:
- Bundled specs (`crates/completion/specs/`): `git`, `cargo`, `docker`, `kubectl`, and more.
- User specs merged on top:
  - Linux: `~/.config/souris-terminal/completions/*.json`
  - Windows: `%APPDATA%\SourisTerminal\completions\*.json`

Specs are strictly declarative data — they **never execute commands or scripts** — and are validated against strict schema, file size, nesting depth, and entry limits.

*Full schema reference, argument types (`none`, `string`, `file`, `directory`, `executable`, `choice`), and authoring guide are expanded in Phase 5.*
