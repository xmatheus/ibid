# AGENTS.md — ibid

Rules for whoever edits this repository (people and AI models). The full design is in `docs/superpowers/specs/2026-12-18-notas-design.md`.

## Dependency direction

```
crates/
  core/           types, pure rules, ports (traits) and use cases. No I/O.
  store-sqlite/   adapter for the Store port
  providers/      adapters for the Structurer port: claude, opencode, cursor-agent
  github/         adapter for the CodeHost port: reads GitHub through the gh program
  ui/             Rune app (`ibid-ui`); talks only to the core use cases
  cli/            the `ibid` command-line program; talks only to the core use cases
```

- `core` depends on no other crate in the workspace, nor on `rusqlite`, `std::process`, `std::fs` or `std::net`.
- Adapters depend only on `core`.
- Only `ui` and `cli` know all of them: they are the composition roots, and that is where the pieces are wired together.
- Ports are asynchronous (native `async fn`, with `#[allow(async_fn_in_trait)]`) and fallible. No async runtime in `core` and no `async-trait`.

## The seven rules

1. **Pure rules in `core`:** computing the current state, validating the model's response, choosing candidates and building a project's view are functions without I/O, tested without test doubles.
2. **Invalid states do not compile:** identifiers with their own type for each thing, enums for the kind of claim and of relation, no loose strings.
3. **One set of contract tests per port:** every `Store` adapter, present or future, passes the same tests.
4. **Real model responses recorded as test files,** including the malformed ones, to test JSON reading without calling a model.
5. **Interface checked through Rune's headless mode:** tests with `App::headless_runtime` (`crates/ui/src/testing.rs`, 1280×800 window, each piece found by its `.key(..)`), without opening a window; images only with `--snap`. The scenes with sample notes (`padrao`, `estados`) use the core's test doubles and only exist with the `scenes` feature, which is off in the app: `cargo run -p ibid-ui --features scenes -- --snap tela.png --scene padrao`.
6. **Automatic gates:** `cargo fmt`, `clippy` without warnings and tests, run before any change is accepted.
7. **This `AGENTS.md` at the root** with the rules above and where each kind of change belongs.

## Gates (run all three before accepting a change)

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Invariants

- The tables of messages, claims, entities, relations and retractions only receive INSERT. The only exception is permanent deletion.
- The project↔repository links (the `Repos` port) also only receive INSERT: linking and unlinking are rows, and the last one written wins.
- The colour of a project's icon (the `Store` port: it is project data, not repository data) only receives INSERT: each choice is a row on the surviving project, and its last row wins. On a merge the survivor keeps its own colour; only a survivor that never had one takes the absorbed project's. The kind of icon (repository or folder) is not stored: it follows the links.
- Declared exception: the cache of issues and PRs (and the date of each repository's last read) may be overwritten; it is a copy of GitHub, not the person's data.
- **ibid only reads GitHub.** The `github` crate calls only `gh auth status --active` and `gh api` as GET, with the parameters in the URL. The arguments never contain `-X`, `--method`, `-f`, `-F`, `--field`, `--raw-field` or `--input` (with `-f`/`-F` `gh` switches to POST), and never `gh auth token`. Tests check the exact argv of each call, and no test runs the real `gh`: they use a fake `gh` on the PATH.
- On the command line, only the `ibid github …` commands call `gh`; `note`, `retry`, `answer` and `show` use the cache. The window also calls `gh`, through the same adapter and only to read: on open, every 15 minutes and on the footer's «Tentar».
- Identifiers are UUIDv7, one type per thing; every row stores `device_id`.
- A user's message is never lost: it is written before anything else.
- Model CLIs are called with tools turned off.
- The model never creates projects; it may create people and topics.
- No UI text in `core`: errors are enums.
- Test data in Portuguese with accents ("ação", "não é só", "migração").
- Code comments, doc comments, assertion messages and commit messages are written in English; Portuguese is only for UI strings, CLI user text and test data.

## Which change goes in which crate

| Change | Crate |
|---|---|
| New domain type, id, enum, pure rule | `core` |
| New port (trait) or use case | `core` |
| The "possibly outdated" warning rule, the `RepoRef`/`ItemRef`/`HostItem` types | `core` |
| Project↔repository links and the issue and PR cache (the `Repos` port) | `store-sqlite` |
| SQL schema, migration, queries | `store-sqlite` |
| New model CLI, prompt, reading the response | `providers` (response validation in `core`) |
| `RESPONSE_SCHEMA` (`core/prompt.rs`): changes together with the `CONTRACT` and with the response reading | `core` |
| Reading issues, PRs and repositories through `gh` (read-only) | `github` |
| `ibid github …` commands and the issues and PRs section of `show` | `cli` |
| Screens, components, wiring of the pieces | `ui` |
| Text visible in the window, in both languages | `ui/src/i18n.rs` |
| Colors, spacing and type | `ui/src/theme.rs`, copied from `design/guia/tokens.css` |
| Commands, arguments and texts of the command line | `cli` |
