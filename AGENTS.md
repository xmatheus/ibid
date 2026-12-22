# AGENTS.md — ibid

Rules for whoever edits this repository (people and AI models). The full design is in `docs/superpowers/specs/2026-12-18-notas-design.md`.

## Dependency direction

```
crates/
  core/           types, pure rules, ports (traits) and use cases. No I/O.
  store-sqlite/   adapter for the Store port
  providers/      adapters for the Structurer port: claude, opencode, cursor-agent, agy (Antigravity)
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
5. **Interface checked through Rune's headless mode:** tests with `App::headless_runtime` (`crates/ui/src/testing.rs`, 1280×800 window, each piece found by its `.key(..)`), without opening a window; images only with `--snap`. The scenes with sample notes (`padrao`, `estados`, …) use the core's test doubles and only exist with the `scenes` feature, which is off in the app: `cargo run -p ibid-ui --features scenes -- --snap tela.png --scene padrao [--theme light|dark] [--size 720x480] [--lang pt|en]`. Built without `scenes`, `ibid-ui` refuses every argument (exit code 2): the shipped program has no tooling. Every scene in `SCENES` has a board test in `boards_test.rs` or is listed in its `WALK_ONLY` (a test checks it), and the clipping walk runs every scene in both languages, both themes, at 720×480 and 1280×800. Worker tests that count what the screen reader heard wait for the start-up report first (`testing::started`).
6. **Automatic gates:** `cargo fmt`, `clippy` without warnings and tests, run before any change is accepted.
7. **This `AGENTS.md` at the root** with the rules above and where each kind of change belongs.

## Gates (run all four before accepting a change)

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p ibid-ui --features scenes --all-targets -- -D warnings
cargo test --workspace
```

## Invariants

- The tables of messages, claims, entities, relations and retractions only receive INSERT. The only exception is permanent deletion.
- The project↔repository links (the `Repos` port) also only receive INSERT: linking and unlinking are rows, and the last one written wins.
- Which `gh` account reads a repository (`Repos::set_repo_account`) only receives INSERT: each choice is a row of the repository, whichever projects link it, its last row wins, and no login means the account active in `gh`. Linking writes it (`import_and_read`, `link_and_read`: the account of the `CodeHost` they get), and every read of the repository, cited items included, goes through `CodeHost::as_account`. An account that left `gh` is `HostError::NoAccount`, never a silent read with another one. The command line links with the active account.
- The colour of a project's icon (the `Store` port: it is project data, not repository data) only receives INSERT: each choice is a row on the surviving project, and its last row wins. On a merge the survivor keeps its own colour; only a survivor that never had one takes the absorbed project's. The kind of icon (repository or folder) is not stored: it follows the links.
- A colour of the person's own (`ProjectColor::Custom`) is stored as `#rrggbb` in the same rows and drawn exactly as chosen; the last one applied is also an insert-only settings row (`last_custom_color`, written only when it changes), the tenth swatch after a restart; in the window it reaches the screen only through `theme::chosen`, the one entry point the no-colour-outside-`theme.rs` guard allows.
- A project's name (`Store::rename_project`) only receives INSERT: each rename is a row on the surviving project (`project_name_log`), and its last row wins; the entity row keeps the name it was created with. Old `#name` tags in old notes keep pointing at the project by id. A name renamed away is free for a new project.
- Excluding a project (`Store::set_project_excluded`) only receives INSERT: each exclusion or restoration is a row on the surviving project (`project_exclusion_log`), and its last row wins; the same transaction writes, at the same instant, a retraction of every item of the project that was not already retracted or pending and does not also belong to another live project (such an item stays in force and only stops showing the excluded project while the exclusion is in force). Restoring retracts exactly those retractions, plus those another exclusion still in force wrote on the project's items. The retractions an exclusion in force wrote (`held_by_exclusions`) belong to restoring it: they never make a note undone, undo, redo and an item's «Restaurar» leave them alone, and «Excluídos» lists only what the person deleted, so a note row never purges them. Restoring is refused while any name of the project or of a project merged into it answers for another project: the store says which name (`StoreError::NameTaken(name)`), and the use case says whether it is the project's own (`ProjectTrashError::Taken { name, own }`: `own` means «Renomear e restaurar» fixes it; an absorbed name is fixed only by renaming or excluding the other project). An excluded project refuses rename (except through «Renomear e restaurar»), colour, repository links, merges and moving an item into it (`Excluded`). An item that is not retracted or pending and whose projects are ALL excluded (an older database, or an item restored by the person while its project is excluded) is held by the last of those exclusions without any row: the pure rule `state::orphan_holds` adds one hold per such item (id = the item's UUID) to what every read judges with (`standing::in_force`, `standing::retractions_seen`, and so `held_by_exclusions`), so the card, item lines, search, palette, project page, item page, «Excluídos» (counted with that project) and the model's candidates take it as gone, and it is back as soon as any of its projects is live. Plans that write read `store.retractions()`, never the holds, and `restore_project` writes no retraction of a hold. An excluded project leaves `entities` and `entity_by_name` (sidebar, search, the `#` popup, the model's candidates) and frees its name; it is never deleted for good, and no `gh` call is made.
- Which project an entity id stands for is resolved by id through merges (`Store::survivor`, the core helper `entities::live_project`, which also says None for a survivor in «Excluídos»), never by name: an excluded project frees its names, and a new project that takes one is another project. Names only resolve what the person or the model types (`#name`, the CLI argument, the search, the `#` popup, the model's entities).
- Declared exception: the cache of issues and PRs (the date of each repository's last read, whether its first read was cut, `host_cap`, and the words of each cached title, `host_item_word`) may be overwritten; it is a copy of GitHub, not the person's data.
- A project page reads and draws only what it shows. `project_page(store, id, now, &PageWant)` judges every item from its outline (`Store::outline_of_entity`: no text, the relations that touch them) for the counts, and reads whole only the rows the `PageWant` shows (the first `SECTION_FIRST` of each list, «Mostrar mais» 50 at a time, a «não valem mais» or «inativos» list only while open, a closed group only its count); issues and PRs come from `Repos::host_summary` (counts plus the first rows). The window draws the head and `page-skeleton-*` rows until the worker's answer lands; every «Mostrar mais», opened list, order change or reveal of an unread row (`PageWant::reveal`) asks the worker again (`Job::Project(id, want)`), and the quick lane answers a page asked again before it was read with `Event::Project(seq, None)`. After an organized note the organizer reports only the touched projects' lines (`sidebar_rows`, `Event::SidebarRows`), and the open page is read again only if it is one of them. `examples/bench.rs project` times these on a seeded file.
- «Pendências» (`usecases::todo`) judges the outline of every live project (the inbox too, an item of two projects once) and reads whole only the first `SECTION_FIRST` rows of each open group. The same read gives the sidebar's number (overdue plus due today, `TodoWant::counts`), asked again whenever the sidebar or the day changes. It costs what `sidebar` costs, so it runs on the search thread (`worker/search.rs`, only the newest request of each kind), never on the one that saves notes.
- Organizing a note reads a bounded set, whatever the size of the file: `gather_candidates` pages each tagged entity newest first (`Store::claims_of_entity_before`) and judges only what it read (`Store::retractions_touching`); `listed_host_items` asks for the top open titles that share a word with the note (`Repos::host_items_sharing`). Both pick exactly what the pure rules (`pick_candidates`, `pick_host_items`) pick over everything; `usecases/tests/bounded.rs` and the store contract check it, and a spy counts the rows read.
- **ibid only reads GitHub.** The `github` crate calls only `gh auth status` (`--active`, or `--json hosts` for the list of accounts), `gh auth token --hostname github.com --user=<login>` for a repository linked with a chosen account, and `gh api` as GET, with the parameters in the URL. The arguments never contain `-X`, `--method`, `-f`, `-F`, `--field`, `--raw-field` or `--input` (with `-f`/`-F` `gh` switches to POST), and never `gh auth switch` (it would change the person's `gh`). The token of a chosen account goes only to that one `gh api` call, in its environment (`GH_TOKEN`), and is dropped: it is never stored, kept in the adapter, logged, shown or put in an argument or an error. Tests check the exact argv of each call, and no test runs the real `gh`: they use a fake `gh` on the PATH.
- On the command line, only the `ibid github …` commands call `gh`; `note`, `retry`, `answer` and `show` use the cache. The window also calls `gh`, through the same adapter and only to read, and only when: the window opens; every 15 minutes; the person presses the footer's «Tentar de novo» or «Atualizar» (project page, Configurações › GitHub); or the person lists repositories in «Novo projeto» / «Vincular repositórios» and creates or links projects from that list (`Job::ReadHost`, `Repos`, `Import`, `Link` in `worker/host.rs`); or a note sent from the window cites an issue or PR not in the cache, or one of a repository no project links, which is read alone (`repos/{o}/{r}/issues/{n}`) before the note goes to the model (`Job::ReadItems`; at most 10 per note, `host::MENTION_READ_CAP`; one GitHub answers 404 for is not asked for again while the window is open). The organizer leaves that note waiting until the read ends, 30 s at most (`worker::Held`).
- What a read takes (`usecases::read_host`): a repository never read gets its 300 most recently updated open items (`state=open&sort=updated&direction=desc`, never `--paginate`); a later read gets only what changed since the last one (`state=all&since=…&sort=updated`, at most 500), `since` being the earlier of the last read's local instant and the newest change the cache holds (GitHub's clock), minus five minutes. Page k asks `per_page=101-k&page=k`, so it starts before the previous page ended and an item closing mid-read skips no other; repeats are dropped. 500 changes fall back to the first read, which keeps those changes too. After a first read or a fallback, the cached open items that came back in neither list are read alone, at most 30 (`host::ALONE_READ_CAP`, cited ones first); the rest leave the cache (`Repos::forget_host_items`) rather than stay open on no evidence. A first read cut at 300 asks for `repos/{o}/{r}` (`open_issues_count`), and so does every later read until the cache holds them all. The prompt lists the cited items and at most 12 open ones whose titles share words with the note (`host::pick_host_items`).
- Identifiers are UUIDv7, one type per thing; every row stores `device_id`.
- A user's message is never lost: it is written before anything else.
- Model CLIs are called with tools turned off, away from the person's own configuration (hooks, plugins, MCP servers), with the prompt on stdin and never in the arguments (`providers/src/claude.rs`, `agents.rs`). OpenCode and Antigravity get an agent with no tools plus deny rules; Cursor cannot drop its tools, so it gets `--mode ask` plus deny rules in a configuration folder of ibid's. Changing any of these flags means running `cargo test -p ibid-providers real_tools_stay_off -- --ignored` (it spends the subscriptions).
- Only Claude Code's models are known without asking (`known_models`); the others' depend on the account and are listed by running the program (`list_models`), only from the settings or an opened model menu, never on the thread that saves notes. «Automático» (`AUTO_MODEL`) passes no `--model`. Changing the program stores its default model with it (`switch_provider`): a model name of one means nothing to another.
- The model never creates projects; it may create people and topics.
- «Notas sem projeto» is the reserved project (`INBOX_NAME`); no project may take its stored name or the names it is shown as in either language (`model::reserved_project_name`).
- One window per notes file: before opening the database the window takes `<notes file>.lock` beside it (`ibid.db` → `ibid.db.lock`; `File::try_lock`, held in `compose::Deps.lock` for the life of the worker; the OS releases it when the process ends); a second window shows «O ibid já está aberto em outra janela.» and only «Fechar»; a lock that fails for another reason shows that reason. The command line does not take the lock and keeps working beside the window. Tests and scenes open databases and locks only under temp dirs.
- A note cancelled by the person («Cancelar») stays «Não organizada» and is organized again only when the person asks; the automatic retry covers only the failures where the model did not answer (unavailable, logged out, offline, timeout).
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
| Timing reads on a seeded file (`examples/seed.rs`, `examples/bench.rs`; release build, on a copy: the bench writes) | `store-sqlite` |
| SQL schema, migration, queries | `store-sqlite` |
| New model CLI, prompt, reading the response | `providers` (response validation in `core`) |
| `RESPONSE_SCHEMA` (`core/prompt.rs`): changes together with the `CONTRACT` and with the response reading | `core` |
| Reading issues, PRs and repositories through `gh` (read-only) | `github` |
| `ibid github …` commands and the issues and PRs section of `show` | `cli` |
| Read models the screens show: `project_page` (with its `PageWant`, the grouping in `project_page::groups`, the outline judged in `usecases/outline.rs`), `item_page`, `palette` (search), `card` | `core` |
| Use cases of the item panel, the settings and the upkeep (`usecases/{item,settings,upkeep}.rs`) | `core` |
| Editing an item's text by hand (`usecases/edit_claim.rs`: a new item by the person plus `Supersedes`, like `move_claim`; `item_page::is_edit`) | `core` |
| Where an item opens, beside or as a page (`usecases/settings.rs::ItemOpening`); the item as a page is `ItemPanel.as_page`, drawn by `view/shell.rs` in place of the content, which stays mounted with `.hidden(true)` | `core` (setting), `ui` (page) |
| The colour of a project's icon (`Store::set_project_color`, rule `model::colors_in_force`) | `core` (port), `store-sqlite` (table) |
| Renaming and excluding a project (`usecases/entities.rs::rename_project`, `usecases/project_trash.rs`) | `core` (use cases, ports), `store-sqlite` (tables) |
| The project page's head (`view/project/head.rs`: menus, chips, rename field, delete dialog, undo strip) and its state (`screens/project_head.rs`, `screens/project_acts.rs`); the sidebar row's menu reuses them (rename and delete go to the project's page first) | `ui` |
| Completing a task from its row, and its 8 s strip over the field (`screens/complete.rs`, `view/complete.rs`); the panel's own strip stays in `screens/item.rs` | `ui` |
| «Pendências»: the read (`usecases/todo.rs`), the page and the sidebar row (`screens/todo.rs`, `view/todo.rs`); it has no compose field, and its rows share keys, arrows and completion with a project page through `RowKey` and `project::list_of` | `core` (read), `ui` (page) |
| «Excluídos» (the trash): the read model (`deleted.rs`, `usecases::deleted`), deleting an item with its copy lineage (`usecases::delete_item`); the page and the sidebar row (`screens/deleted.rs`, `view/deleted.rs`); purge stays whole-message only | `core` (read, use case), `ui` (page) |
| State and keys of each screen and overlay (`ui/src/screens/<screen>.rs`); a screen reads another only through the functions it exports | `ui` |
| Drawing of each screen (`ui/src/view/<screen>…`); shared pieces (buttons, tags, skeleton rows) in `ui/src/view/parts.rs` | `ui` |
| Changing the current screen (`State::screen` is assigned only here) and `Esc` order | `ui/src/nav.rs` |
| The single-window lock and opening the database | `ui/src/compose.rs` |
| Screens, components, wiring of the pieces | `ui` |
| Text visible in the window, in both languages: shared text in `ui/src/i18n.rs`, each screen's in `ui/src/i18n/<screen>.rs` | `ui` |
| Colors, spacing and type | `ui/src/theme.rs`, copied from `design/guia/tokens.css` |
| Commands, arguments and texts of the command line | `cli` |
