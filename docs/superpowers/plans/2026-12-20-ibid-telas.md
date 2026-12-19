# ibid — Plano 4: as outras telas — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The window stops being only a chat: the sidebar leads to «Notas sem projeto» and to each project, an item opens in a side panel and can be moved, completed and undone, `Ctrl K` searches, «Novo projeto» creates a project by hand or from GitHub repositories, «Ajustes» chooses the program, the model and the guidance, and a note being organized can be cancelled.

**Everything here follows PROPOSALS.** Boards 08–11 and the folders `projeto/`, `item/`, `busca/`, `novo-projeto/`, `ajustes/` were drawn overnight and the owner has not approved them; the owner allowed building them now and reviews in the morning («pode construir no código sim! amanhã revisamos»). So: one module per screen, no screen reaching into another's state, and every task ends with a list **"What the owner may change"**. An implementer who finds a cheaper way to keep one of those choices easy to flip takes it.

**Architecture:** Same two composition roots (`cli`, `ui`) over `core`. Every rule a new screen needs becomes a `core` read model or use case first (Tasks 3–4), used by both roots; the window only shows and asks. `State` keeps the chat for the whole session and a `Screen` says what the main area shows; overlays (item panel, project picker, search, new-project dialog) are fields of `State`, each owned by its module. The worker keeps its lanes (store now / organize in order / read GitHub) and gains one for search, so a slow query never delays storing a note.

**Tech Stack:** unchanged from plan 3 — Rust 1.99.1 edition 2024; `rune` at rev `45ab7129ed9d948b3f8c39add9f078e71dc27c25`; `pollster`; `ibid-core`, `ibid-store-sqlite`, `ibid-providers`, `ibid-github`. No new dependency. `cargo` is at `~/.cargo/bin/cargo`.

**Spec:** `docs/superpowers/specs/2026-12-18-notas-design.md` (sections "Telas", "Entidades", "Provedores", "GitHub", "Prompts"). Brief: `DESIGN.md`. Tokens and components: `design/guia/tokens.css`, `design/guia/components.css` (the blocks dated 19/12). Boards: `design/telas/chat/08…11`, `design/telas/projeto/{00,01,02}`, `design/telas/item/{00,01}`, `design/telas/busca/01`, `design/telas/novo-projeto/01`, `design/telas/ajustes/{01,02}`. Built options: **project = A (sections by kind), item = A (side panel, 384 px)**. Rune facts: `.superpowers/sdd/plan3-research.md` §1.4–1.6. Plan 3 and its ledger: `docs/superpowers/plans/2026-12-19-ibid-chat.md`, `.superpowers/sdd/2026-12-19-ibid-chat/{progress,final-findings,owner-decisions}.md`.

## Global Constraints

- **`AGENTS.md` holds.** `core` has no I/O and no UI text (errors are enums); adapters depend only on `core`; only `ui` and `cli` know every crate. Message, item, entity, relation and retraction tables only receive INSERT (the permanent purge is the one exception); project↔repository links are insert-only too; the issue/PR cache may be overwritten. A user message is never lost: it is stored before anything else. Model CLIs run with tools off. The model never creates projects (it may create people and topics). Ids are UUIDv7, one type per thing; every row keeps `device_id`. Test data in Portuguese with accents ("ação", "não é só", "migração", "água viva").
- **Gates before a task is accepted:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy -p ibid-ui --features scenes --all-targets -- -D warnings`, `cargo test --workspace`. `unsafe_code` is forbidden. Read every `test result` line before reporting green and paste them literally in the report.
- **Safety, for every implementer and reviewer:** never a real model and never the real `gh` in tests — fakes only (`ibid_core::testing::{MemStore, FakeStructurer, FixedClock, FakeHost}`, `crates/ui/src/testing.rs`). Before any `cargo test` or snap, put a directory of trap programs (`claude`, `gh`, `opencode`, `cursor-agent`, `xdg-open`, each appending its argv to a log and exiting 1) first in `PATH`; the log must be empty at the end, and the report says so. No test, scene or snap reads the real environment or opens a database outside a temp dir. `ibid-ui` is run only as `cargo run -p ibid-ui --features scenes -- --snap <png> --scene <name> --theme <light|dark> --scale 1 [--size WxH] [--lang pt|en]`. Never run `ibid`, `ibid-ui` without `--snap`, `gh` or `claude`. Never push. Commits per task, without attribution lines.
- **ibid only READS GitHub.** `crates/github` calls only `gh auth status --active` and `gh api` in GET with the parameters in the URL; never `-X`, `--method`, `-f`, `-F`, `--field`, `--raw-field`, `--input`, never `gh auth token`. No task of this plan adds a `gh` call or argument (Task 12 changes only how the child is waited for; the argv tests must pass unchanged). In the window, GitHub is read at start, every 15 minutes, and when the person asks («Tentar», «Ler agora», «Procurar de novo», creating or linking from repositories).
- **Wording (owner's rules, binding):** messages clear and simple, saying what happened and what the person can do, and TRUE. No first person, no greeting, no exclamation mark, no emoji. Nothing may suggest ibid writes to GitHub: for GitHub only "ler / lido / lendo" ("read / reading"), never "atualizar / sincronizar / enviar / importar / refresh / sync / update". UI words: "item" (never "afirmação"), "organizar" (never "estruturar"), "Notas sem projeto" (never "Caixa de entrada"/"inbox"). Adding a project is «Novo projeto» / "New project": a generic term, because people create projects by hand too. One verb for keeping things: «guardar», in English "saved" (never "kept"/"stored"); for programs English says "response / respond" ("answer" only for the person's reply to a question). Quotes as `i18n.rs` already writes them.
- **Every visible string lives in `crates/ui/src/i18n.rs`** (or a submodule `crates/ui/src/i18n/<screen>.rs` holding `impl T` blocks), in pt-BR and English, through the two mechanisms already there. The guard tests (`SAME` list, forbidden stems in both languages, no empty or equal text) must cover every new string: extend their coverage in the same commit. The sentences in this plan are exact; where a task says "existing sentence", reuse the method, do not write a second one.
- **Design:** spacing in multiples of 8 (4 for small inner gaps, as the guide); radius 4/6/8/999; Atkinson Hyperlegible Next and Mono, weights 400 and 600; accent steel blue. NEVER a coloured left bar on a selected list item: a selected row is the tint only, and its font weight does not change. Colours only in `theme.rs`, copied from `design/guia/tokens.css` (the test that parses the file keeps them equal); sizes named in `theme::size`. At most one primary action per screen state («Enviar» is the window's; a dialog's primary exists only while the dialog is open and the field behind it is inert). Light and dark for every state. Everything reachable by keyboard; focus ring only from the keyboard. Minimum window 720×480; narrow layout below 960 px. Something that acts is a bordered button; something that navigates or expands is an underlined link. A control that does nothing is not drawn.
- **Scenes and boards:** every scene a task names is added to `SCENES` (feature `scenes` only, built from the core fakes and `sample.rs`, never from the real environment), to the list in the test `the_snapshot_scenes_exist`, and gets a `boards_test` entry that finds each piece by its `.key(..)`. A task's report shows its scenes rendered in light and dark beside the board it follows.
- **One module per screen:** state and keys in `crates/ui/src/screens/<screen>.rs`, drawing in `crates/ui/src/view/<screen>…`, text in `crates/ui/src/i18n/<screen>.rs`. A screen module reads another screen's state only through the functions that screen exports. This is what keeps each proposal cheap to change.
- **Times and names:** `14h02` / `14:02` (24 h in both languages), `18/12` / `Dec 18`; project and repository names exactly as stored.
- **The window stays usable:** nothing that reads the database, runs a program or reads a file runs on the UI thread; a reply that arrives for a screen or query the person already left is dropped by its request number (`Seq`).

## Out of this plan

Said explicitly so nobody builds them: **browser device login for GitHub** (the GitHub App; «Entrar pelo navegador» and «Entrar de novo» are not drawn), **cloud sync**, **meeting transcription**, **other providers** — `opencode` and `cursor-agent` stay refused by `ProviderKind::unsupported_reason`, and `agy` was tested and NOT added because no flag turns its tools off. Also out: a person page (a person is a search filter), renaming and merging projects in the window, unlinking a repository in the window (`ibid github unlink` does it), per-project guidance, sending images to the model, answering questions from the notes.

## Carried in / left out

| Debt (from the ledger) | Decision | Why |
|---|---|---|
| `Chat` out of `Screen`, `worker.rs` split, Store rules in `ui` | **In, Task 1** | With a second screen, `events::apply` would drop `Captured`/`Failed(Note)` and lose a note. |
| One `Button`, `icon_button`, `error_row`, … | **In, Task 2** | Seven new screens would otherwise copy the four button functions again. |
| Model child outlives the parent | **In, Task 12** | Same mechanism as «Cancelar»: one cancel flag kills the process group. |
| Single-instance guard | **In, Task 13** | Two windows on one file both call the model for the same waiting note (paid twice) and the second never hears the first's events. |
| `ibid-ui` release build without Rune tooling | **In, Task 13** | One `cfg!` in `check_args`: without the `scenes` feature every argument is refused. |
| CLI's first-person GitHub sentences | **In, Task 13** | Owner's rule; the window now shows the same facts in the third person. |
| Recording a real logged-out envelope | **Controller only**, not a task | Needs a real `claude`; agents never run it. |
| Stream windowing for long histories | **Left out** | Measured in plan 3: 500 cards 6 ms/frame, and the stream loads 50 per page; 500 cards means scrolling to the top nine times. Revisit with `El::virtual_rows` when someone reports it. |
| `cli/main.rs` split | **Left out** | No behaviour; this plan only moves rules out of it (Tasks 1, 4), which already shrinks it. |
| Removing a project | **Left out** | Needs a product decision the boards do not make (what happens to its items in an insert-only store). |
| Other first-person CLI sentences («não consegui organizar») | **Left out** | Outside GitHub; approved with plan 1. Listed for the owner. |
| Name uniqueness by accent (Ágata/agata) | **Left out** | A Store contract change; the new-project dialog says "já existe" exactly when core does. |

## Decisions made in this plan (for the owner)

Each is the cheapest true reading of a proposal against the code as it is. "Cost if wrong" is what changing it later takes.

1. **«Concluir» by hand is a relation `Concludes` from the item to itself**, written by a new Store method. Core had no way to complete a task without a note. — Cost if wrong: a small core rule and one port method to replace; rows already written would need a reading rule.
2. **«Desfazer a troca» retracts only the replacement relation**: the earlier item is back in effect and the newer one stays in effect too (when the replacement was a move, the moved copy is retracted as well). — Cost: one use case.
3. **A pending item has no actions in the panel**, only «Responder no chat»: core refuses to move or undo while a question is open. The board shows Mover and Desfazer there. — Cost: core rules for pending items.
4. **The state "origin message deleted forever" is not built**: the permanent purge removes the items with the message, so it cannot happen.
5. **«abrir» on a compact result keeps opening the card** (plan 3, approved boards); the item panel opens from an item row. The item board says «abrir» opens the panel. — Cost: one handler.
6. **`Ctrl Z` keeps one meaning** (typing, else the newest organized note). The 8 s «Desfazer» after moving or completing is a button without a key cap; the boards show `Ctrl Z` on it.
7. **Only Claude Code can be chosen.** `opencode` and `cursor-agent` appear in Ajustes as installed or not, never selectable, with the reason. With one usable program installed, the first run chooses it by itself (the board's "um só" state). **No test call** is made on choosing: the first note is the test and the existing banners say what failed. — Cost: a probe job.
8. **No install commands are shown** (the board says "conferir cada um antes de construir" and no agent may check them): the sentence names the program. — Cost: three strings.
9. **Repository rows show the name only** (plus «já é um projeto»): the `CodeHost` port carries no private/archived/age, no account name, no `gh` version. — Cost: port, parser and fixtures.
10. **Ajustes › Dados shows the file and its size**, not the note and image counts (no port method counts them).
11. **Guidance: «Restaurar o padrão» puts the default text in the field and does not save**; the person presses «Guardar». The verb is «guardar», not the board's «salvar» (DESIGN.md decision of 19/12). "Guardado hoje às 09h02" on opening is not shown (settings keep no readable time); the line appears after a save in this session.
12. **Project header says «Criado em 02/12»** for every project, then its linked repositories; "Criado a partir de 2 repositórios" is not recorded anywhere.
13. **A cancelled note says «você cancelou»**, without the time of the board. — Cost: a time on the card.
14. **GitHub problems stay in the sidebar footer** (plan 3 rule); the banner «O acesso ao GitHub venceu» with «Entrar de novo» belongs to the browser login and is not built.
15. **Search:** recents are of this session only; the list shows up to 50 items out of the 200 newest matches and says «mais de 200 resultados» beyond; the "nothing found" hint does not compute a shorter word.
16. **Keyboard:** `Esc` with nothing open puts the caret in the writing field; the stream is one Tab stop and ↑ ↓ walk its messages.
17. **One writing field for the whole window:** text typed in the chat is still there on a project page.
18. **Sections with many rows open 50 at a time** when more than 50 remain.

## Review Focus

1. **A note sent while another screen is open.** Enter in the chat, open a project before the store answers: the note is captured and shown on return; if the store fails, the text is back in the field with «Não guardada». Task 5, `a_note_sent_before_leaving_the_chat_is_captured_or_put_back`.
2. **Search with 10 000 items.** A two-letter query over 10 000 matching items reads at most the scan cap, typing never waits, and a note sent meanwhile is stored at once. Task 3, `find_over_10_000_items_stops_at_the_scan_cap`; Task 9, `a_slow_search_delays_neither_typing_nor_storing_a_note`.
3. **A project with 300 open items.** The page builds a handful of rows, «Mostrar mais» adds 50, ↑ ↓ still reach every row. Task 6, `a_project_with_300_open_tasks_builds_few_rows`.
4. **Moving an item that changed meanwhile.** A note organized while the list was open replaced the item, or the destination was merged into another project: nothing is half-written; the row says what happened or lands in the surviving project. Task 4, `moving_into_a_merged_project_lands_in_the_survivor`; Task 7, `moving_an_item_replaced_meanwhile_says_so_and_moves_nothing`.
5. **Settings saved while a note is being organized.** That note ends with the model it started with; the next uses the new one; the guidance field keeps its text if the save fails. Task 11, `a_model_changed_during_a_call_applies_to_the_next_note`.
6. **Cancel racing the model's response.** Whichever lands first wins whole: either the card with its items, or «Não organizada · você cancelou» with nothing written; never both, never a process left. Task 12, `a_response_that_lands_before_the_cancel_wins`.

---

### Task 1: refactors with no behaviour change

Required before anything else (final review of plan 3, "Not now"). Today `events::apply` does nothing unless `s.screen` is `Screen::Chat`: with any other screen a `Captured` or `Failed(Note)` would be dropped and the stash in `sending` never restored.

**Files:**
- Modify: `crates/ui/src/{state.rs,events.rs,app.rs,load.rs,attach.rs,compose.rs,sample.rs,testing.rs,boards_test.rs,lib.rs}`, every file in `crates/ui/src/view/`, `crates/ui/src/worker.rs`, `crates/ui/src/worker/host.rs`
- Create: `crates/ui/src/worker/{quick.rs,organizer.rs,tests.rs}`, `crates/ui/src/scenes.rs`, `crates/core/src/usecases/upkeep.rs`, `crates/core/src/usecases/tests/upkeep.rs`
- Modify: `crates/core/src/usecases/{mod.rs,question.rs}`, `crates/cli/src/main.rs`

**Interfaces (consumes):** everything as it stands at `e07f9d7`.

**Interfaces (produces):**
```rust
// ui/state.rs
pub enum Screen { Fatal(OpenError), Chat }                       // later tasks add variants; the chat no longer lives inside
pub struct State { pub screen: Screen, pub chat: Chat, /* every other field as today */ }
pub struct Chat { pub shell: Shell, pub stream: Stream, pub composer: Composer }
/// What every screen shows: sidebar, banner, clocks, closing.
pub struct Shell { inbox_open, projects, drawer, health, host, host_asked, host_detail_h, stale, retrying, retried_at,
                   wall, now, clock, tz, provider, queued, closing, loaded, reloading, load_failed, organizer_error }
/// The messages and what the person opened in them.
pub struct Stream { cards, more_above, expanded, full_text, all_items, far_from_bottom, loading_older, started, took,
                    thumbs, images_not_read, acting, card_errors, drafts, menu, purge, stream_rev }
/// The writing field and everything waiting to be sent.
pub struct Composer { field, popup, popup_note_h, source, send_error, attached, next_attached, batch, refused, dropping,
                      reading, reading_since, dropped_reads, choosing, sending, restored }
// core usecases/upkeep.rs — rules the window applied straight on the Store port
pub async fn purge_touches<S: Store>(store: &S, id: MessageId) -> Result<Vec<MessageId>, StoreError>; // notes whose cards change when `id` is purged: those replacing or completing its items, and those whose items come back
pub async fn stalled<S: Store>(store: &S, scan: usize) -> Result<Vec<(MessageId, StructureFailure)>, StoreError>; // among the newest `scan`, oldest first: unavailable, logged out, offline, timeout
pub async fn mark_internal<S: Store, C: Clock>(store: &S, clock: &C, id: MessageId) -> Result<(), StoreError>;
pub async fn gone<S: Store>(store: &S, id: MessageId) -> Result<bool, StoreError>;                     // purged while the model was thinking
pub async fn oldest_read<S: Repos>(store: &S, repos: &[RepoRef]) -> Result<Option<DateTime<Utc>>, StoreError>; // None when any was never read
// core usecases/question.rs — both now say which note they changed
pub async fn answer<S: Store, C: Clock>(store: &S, clock: &C, q: QuestionId, text: &str) -> Result<MessageId, StoreError>;
pub async fn dismiss<S: Store, C: Clock>(store: &S, clock: &C, q: QuestionId) -> Result<MessageId, StoreError>;
```
Field names, types and defaults are the ones `Chat` has today, only regrouped. `worker.rs` keeps `Job`, `Event`, `JobError`, `Seq`, `Backend`, `Worker`; `Quick` and its `run` go to `worker/quick.rs`; `organizer`, `organize_one`, `back_to_queue` to `worker/organizer.rs`; the `#[cfg(test)] mod tests` to `worker/tests.rs`. The scene functions and `SCENES` move from `app.rs` to `scenes.rs` with names and order unchanged.

- [ ] **Step 1:** Before touching code, render every scene of `SCENES` in light and dark at 1280×800 and at 720×480 into a scratch directory (the baseline). Record the count of tests per crate from `cargo test --workspace`.
- [ ] **Step 2:** Core first. Tests in `usecases/tests/upkeep.rs` with `MemStore`: `purge_touches` returns the note that replaced an item of the purged note and the note whose item comes back, each once; `stalled` skips `InvalidResponse` and `Internal` and respects `scan`; `oldest_read` is `None` when one repository was never read; `gone` is true only after a purge; `answer` and `dismiss` return the question's note. Run: fail. Implement. `cli` uses `answer`/`dismiss`' new return and any of the five wherever it applies the same rule today (grep `set_message_state(`, `last_read(`, `.question(` in `crates/cli/src`); CLI end-to-end tests pass with no expectation changed.
- [ ] **Step 3:** `ui`: the worker calls the five use cases instead of the port. Add a guard test `the_window_applies_no_store_rule_of_its_own` that greps `crates/ui/src` outside `#[cfg(test)]` code, `sample.rs` and `testing.rs` for `set_message_state(`, `relations_touching(`, `claims_of_message(`, `.question(`, `last_read(`, `message_state(` and expects none.
- [ ] **Step 4:** Split `worker.rs`; move the scenes; regroup `Chat`. `events::apply` and `events::change` take `&mut s.chat` unconditionally (no `match` on the screen); `view::message::with_chat` returns the chat always. Test edits are mechanical only: field paths and constructors; no assertion, test name or expected value changes, and no test is removed.
- [ ] **Step 5:** Acceptance: the same number of tests per crate, all green; every scene rendered again is byte-identical to the baseline (`cmp`); the three gates and the `scenes` clippy. No file under `crates/ui/src` created by this task is over 700 lines except `worker/tests.rs`.
- [ ] **Step 6:** Commit `refactor(ui): o chat vale a sessão inteira, o trabalhador em três arquivos e as regras da Store em casos de uso do core`.

**What the owner may change:** nothing visible. The grouping of fields is internal.

### Task 2: shared view pieces

From the review of the views (`owner-decisions.md`, "Before plan 4"). Today `parts.rs` has `button`, `button_sm`, `button_sm_disabled`, and views build plain and danger buttons, error rows, fields and scrims by hand.

**Files:**
- Modify: `crates/ui/src/view/parts.rs` and every view that builds one of these by hand (`composer.rs`, `ask.rs`, `dialog.rs`, `banner.rs`, `sidebar.rs`, `fatal.rs`, `actions.rs`, `attach.rs`, `message.rs`, `result.rs`, `stream.rs`, `popup.rs`, `empty.rs`), `crates/ui/src/theme.rs` (only names for sizes already in the guide)

**Interfaces (produces):**
```rust
// view/parts.rs
pub(crate) enum Kind { Primary, Bordered, Plain, Danger }   // .btn.primary / .bordered / .plain / the destructive: bordered, danger text
pub(crate) enum Size { Md, Sm }                             // 32 / 24 high; padding 16 / 8
pub(crate) struct Button<'a> { /* private */ }
impl<'a> Button<'a> {
    pub fn new(key: &'a str, label: &'a str) -> Self;       // Bordered, Sm, enabled
    pub fn kind(self, k: Kind) -> Self;  pub fn size(self, s: Size) -> Self;
    pub fn disabled(self, yes: bool) -> Self;               // .is-disabled: no focus, no press, disabled colours
    pub fn loading(self, yes: bool) -> Self;                // .is-loading: label and key cap hidden under a 12 px ring, same width, not pressable
    pub fn pressed(self, yes: bool) -> Self;                // .is-pressed: the menu it opened is showing
    pub fn cap(self, key: &'static str) -> Self;            // key cap after the label; on Primary only the symbol, no box
    pub fn icon(self, i: &'static rune::Icon) -> Self;  pub fn trailing(self, i: &'static rune::Icon) -> Self;
    pub fn el(self, t: &Theme) -> El;
}
pub(crate) fn icon_button(t: &Theme, key: &str, icon: &'static rune::Icon, name: &str) -> El;   // 24×24, plain, `name` is the accessible label
pub(crate) fn error_row(t: &Theme, key: &str, tag: &str, reason: El, action: Option<El>) -> El; // .status: danger tag, reason, action; min height 24, wraps
pub(crate) fn field_box(t: &Theme, key: &str, look: FieldLook, child: El) -> El;                // .field: border, radius, focus/error/disabled looks
pub(crate) struct FieldLook { pub focused: bool, pub error: bool, pub disabled: bool, pub area: bool }
pub(crate) fn scrim(t: &Theme, key: &str, top: bool, child: El) -> El;                          // .scrim: overlay colour, child centred, or 96 from the top when `top` (`.scrim.is-top`)
pub(crate) fn key_hints(t: &Theme, key: &str, pairs: &[(&str, &str)]) -> El;                    // .hint: key cap + word, 12/16, one line, clipped at the end
pub(crate) fn command(t: &Theme, key: &str, text: &str) -> El;                                  // one mono, selectable command
pub(crate) fn link(t: &Theme, key: &str, label: String, disabled: bool) -> El;                  // replaces link + link_disabled
```
`with_commands` stays and builds its mono parts with the same style `command` uses. `Tag` gains `Success` (`.tag.success`), used from Task 6. The old `button`, `button_sm`, `button_sm_disabled`, `link_disabled` are deleted, not kept as wrappers.

- [ ] **Step 1:** Baseline snaps as in Task 1, Step 1.
- [ ] **Step 2:** Headless tests in `parts.rs`: each `Kind`×`Size` has the guide's height and padding; `disabled` is not focusable and a press does nothing; `loading` keeps the width of the idle button within 0.5 px and hides the label; the cap is inside the button; `icon_button` exposes `name` as its accessible label; `error_row` with a long reason wraps and keeps the action inside the window at 720 px; `link(.., true)` has the disabled colour and is no Tab stop. Run: fail.
- [ ] **Step 3:** Implement; move every existing view onto the pieces. No view outside `parts.rs` sets `.role("button")` or `.role("link")` by hand afterwards: guard test `buttons_and_links_come_from_parts` greps for it (allow-list: `parts.rs`).
- [ ] **Step 4:** Acceptance: every baseline scene byte-identical (`cmp`), in both themes and both sizes; if a pixel differs, the old view was off the guide — name the element and the guide rule in the report and attach both PNGs. Gates. Commit `refactor(ui): um botão, um link e as peças repetidas num lugar só`.

**What the owner may change:** nothing visible.

### Task 3: `core` — what the new screens read

Read models only; no window code. The project page, the item panel and the search list are pure functions over rows the store returns, with thin use cases around them.

**Files:**
- Create: `crates/core/src/{project_page.rs,item_page.rs,palette.rs}`, `crates/core/src/usecases/{lines.rs,pages.rs}`, `crates/core/src/usecases/tests/{pages.rs,palette.rs}`
- Modify: `crates/core/src/{lib.rs,ids.rs,project_view.rs}`, `crates/core/src/usecases/{mod.rs,timeline.rs,sidebar.rs}`, `crates/cli/src/main.rs` (`show` and `search` read through the new functions where they repeat a rule)

**Interfaces (consumes):** `card::CardLine`, `project_view::{load_project, HostItemView}`, `usecases::{search, standings}`, `tags::tag_spans`, `fold::fold`, `upkeep::oldest_read` (Task 1).

**Interfaces (produces):**
```rust
// ids.rs — every id type
pub fn at(&self) -> DateTime<Utc>;                      // the instant inside the UUIDv7 (millisecond precision)
// usecases/lines.rs
pub async fn item_lines<S: Store>(store: &S, claims: &[Claim]) -> Result<Vec<CardLine>, StoreError>; // the rows `card_of` builds, for any items, same order as given; `card_of` is rebuilt on it (one rule)
// project_page.rs — pure
pub struct Section { pub kind: ClaimKind, pub current: Vec<CardLine>, pub pending: Vec<CardLine>,
                     pub replaced: Vec<CardLine>, pub concluded: Vec<CardLine>, pub undone: Vec<CardLine> }
pub struct ProjectPage { pub project: Entity, pub inbox: bool, pub created_at: DateTime<Utc>,
                         pub repos: Vec<(RepoRef, Option<DateTime<Utc>>)>,     // linked, with each last reading
                         pub sections: [Section; 5],                           // Decision, Task, Question, Fact, Idea
                         pub host_items: Vec<HostItemView>, pub recently_closed: Vec<HostItem>, // closed or merged in the last 7 days
                         pub stale: Vec<(ClaimId, HostItem)>, pub unorganized: Vec<Message> }
pub const SECTION_FIRST: usize = 4;  pub const SECTION_STEP: usize = 50;
pub fn sections(lines: Vec<CardLine>) -> [Section; 5];
// item_page.rs — pure
pub enum Who { Person, Model { provider: String, model: String }, HostRead }
pub enum Step { Written, Stored, Asked(String), Answered(String), Replaced(Claim), ReplacedBy(Claim), Completed { by: Option<Claim> } /* None = by hand */,
                Reopened, Undone, Redone, Moved { from: String, to: String }, HostClosed(HostItem) }
pub struct HistoryStep { pub at: DateTime<Utc>, pub what: Step, pub who: Who }
pub enum ItemAction { Complete, Move, Undo, Unreplace, Reopen, Redo }
pub fn actions(line: &CardLine) -> Vec<ItemAction>;
pub struct ItemPage { pub line: CardLine, pub origin: Message, pub steps: Vec<HistoryStep> /* newest first */,
                      pub cites: Vec<HostItem>, pub stale: Vec<HostItem>, pub waits_on: Option<Question>, pub actions: Vec<ItemAction> }
// palette.rs — pure
pub struct PaletteQuery { pub text: String, pub person: Option<EntityId> }
pub struct Found { pub projects: Vec<SidebarRow>, pub people: Vec<(Entity, usize /* items citing them */)>,
                   pub items: Vec<CardLine>, pub total: usize, pub capped: bool }
pub const PALETTE_ROWS: usize = 50;  pub const PALETTE_SCAN: usize = 200;  pub const PALETTE_NAMES: usize = 8;
pub fn hits(text: &str, query: &str) -> Vec<Range<usize>>;   // byte ranges of `text` the query matches: each query word as the start of a word, case and accents folded — the rule of `Store::search_text`
// usecases/pages.rs
pub async fn project_page<S: Store + Repos>(store: &S, project: EntityId) -> Result<Option<ProjectPage>, StoreError>; // None: no such project
pub async fn inbox_id<S: Store>(store: &S) -> Result<Option<EntityId>, StoreError>;
pub async fn item_page<S: Store + Repos>(store: &S, id: ClaimId) -> Result<Option<ItemPage>, StoreError>;
pub async fn find<S: Store + Repos>(store: &S, q: &PaletteQuery) -> Result<Found, StoreError>;
```
Rules. **Sections:** `current` and `pending` together are what the section lists (pending rows carry `Standing::Pending`); decisions, questions, facts and ideas newest first; tasks by due date, undated last, as `project_view` orders them; `replaced` = `SupersededBy`, `concluded` = `ConcludedBy`, `undone` = `Retracted` whose question, if any, was not dismissed; each newest first. An item moved out of the project (replaced by a user-authored copy that no longer names it) is in no list of this project. **`unorganized`:** among the newest 200 notes, those `Unstructured` whose text tags this project (`tag_spans` + the project's name, merges followed). **`actions`:** current task → Complete, Move, Undo; current, other kinds → Move, Undo; replaced → Unreplace; completed → Reopen; undone → Redo; pending → none. **History**, newest first: the note written (person, `origin.sent_at`); stored (the item's author); each question asked and each answer on its note that the item waited on; what it replaced / what replaced it / completed (by the other item's author and date; by hand: `Person`); every retraction and re-retraction aimed at the item or at a relation into it (`Undone`/`Redone`/`Reopened`); `HostClosed` for each cited issue or PR that closed after the item (`who` = `HostRead`, `at` = the item's `closed_at`). A **move** is a replacement by a user-authored item with the same kind and text: it shows as `Moved { from, to }` (project names; the inbox as `INBOX_NAME`, translated by the roots), and the history of the moved copy continues through the item it came from. **`find`:** with text — projects and people whose folded name has a word starting with the folded text, `PALETTE_NAMES` each, projects as `sidebar` orders them; items from `search_text(text, All, PALETTE_SCAN)` → `item_lines`, in-effect first, then the others, newest first inside each, cut to `PALETTE_ROWS`; `total` counts what was scanned, `capped` says the scan hit `PALETTE_SCAN`. With `person` set: only items citing that person (and matching the text, when there is one). Empty text and no person: everything empty. The inbox is never a project row.

- [ ] **Step 1:** Pure tests, built with literals: `sections` groups the five kinds, orders tasks by due date, puts a pending decision in `pending`, a replaced one in `replaced`, drops an item moved away; `actions` for each standing; `history` for: a plain item (Written, Stored); a decision that replaced another after a question (five steps, newest first, like the item board's second frame); an item undone and redone; a task completed by another note, and by hand (`by: None`, `Person`); an item moved from the inbox (one `Moved`, and the earlier steps of the original follow); a cited PR that merged later. `hits("Lançamento passa para março", "mar")` is the range of "mar" in "março"; `hits("Ação em lote", "acao")` covers "Ação"; two words give two ranges; no match gives none. Run: fail.
- [ ] **Step 2:** Use-case tests with `MemStore`: `item_lines` equals the lines of `card_of` for the same items (the old `timeline` tests pass unchanged); `project_page` of board `projeto/01`'s data has 9 decisions in effect with one pending, the counts of replaced/completed/undone, the unorganized note, the stale pair, both repositories with their reading time; of the inbox: `inbox == true`, no repositories; of an unknown id: `None`. `item_page` for a pending item returns the open question in `waits_on`. `find_over_10_000_items_stops_at_the_scan_cap`: 10 000 items containing "migração", query "mi" → `items.len() == 50`, `total == 200`, `capped`, and the store saw one `search_text` call with limit 200 (count calls with a wrapper store in the test). `find` with a person returns only their items; a project named "marketing" and a person "Maria Fernanda" both come for "mar"; the inbox never comes.
- [ ] **Step 3:** Implement. `cli` `show` and `search` use `item_lines`/`project_page` where they rebuild the same rows by hand today; CLI end-to-end output unchanged (no expectation edited).
- [ ] **Step 4:** Gates. Commit `feat(core): a página do projeto, o item com o histórico e a busca como modelos de leitura`.

**What the owner may change:** the order inside sections; which steps the history shows; 4 rows before «Mostrar mais»; 50/200 in search; whether items no longer in effect come after the others.

### Task 4: `core`, `providers`, `cli` — what the new screens write

**Files:**
- Create: `crates/core/src/usecases/{item.rs,settings.rs}`, `crates/core/src/usecases/tests/{item.rs,settings.rs}`, `crates/providers/src/choice.rs`
- Modify: `crates/core/src/ports.rs`, `crates/core/src/testing/{mem_store.rs,store_contract.rs}`, `crates/store-sqlite/src/store.rs`, `crates/core/src/usecases/{mod.rs,entities.rs,repos.rs,structure.rs,move_claim.rs}`, `crates/core/src/card.rs`, `crates/providers/src/{lib.rs,detect.rs}`, `crates/cli/src/{main.rs,model.rs,messages.rs}`, `crates/ui/src/compose.rs`

**Interfaces (consumes):** `Store::add_retractions`, `usecases::{standings, move_claim, create_project, import_repo, read_host}`.

**Interfaces (produces):**
```rust
// ports.rs — Store
/// Completion by hand: one `Concludes` relation from an item to itself. NotFound if the item does not exist;
/// Conflict if `kind != Concludes`, `from != to`, or the relation id exists. Insert only.
async fn conclude_claim(&self, relation: &Relation) -> Result<(), StoreError>;
// card.rs
impl CardLine { pub fn completed_by_hand(&self) -> bool; }       // concluded_by is the item itself
// usecases/item.rs
pub enum ItemError { NotATask, NotCurrent, Blocked { by: ClaimId }, NothingToUndo, Store(StoreError) }
pub async fn conclude_item<S: Store, C: Clock>(store: &S, clock: &C, id: ClaimId) -> Result<RelationId, ItemError>; // in-effect task only
pub async fn reopen_item<S: Store, C: Clock>(store: &S, clock: &C, id: ClaimId) -> Result<(), ItemError>;    // retracts the live Concludes relations into it
pub async fn unreplace_item<S: Store, C: Clock>(store: &S, clock: &C, id: ClaimId) -> Result<(), ItemError>; // retracts the live Supersedes relation into it; if the replacing item is a move, retracts that item too
pub async fn retract_item<S: Store, C: Clock>(store: &S, clock: &C, id: ClaimId) -> Result<(), ItemError>;   // the item and the relations it is `from`; Blocked if another note replaced or completed it
pub async fn restore_item<S: Store, C: Clock>(store: &S, clock: &C, id: ClaimId) -> Result<(), ItemError>;   // retracts the live retraction on it; Blocked as `redo_message`
// usecases/settings.rs — the only place that knows the keys
pub async fn provider<S: Store>(store: &S) -> Result<Option<String>, StoreError>;
pub async fn model<S: Store>(store: &S) -> Result<Option<String>, StoreError>;
pub async fn guidance<S: Store>(store: &S) -> Result<Option<String>, StoreError>;           // None: the default (never saved, or saved empty)
pub async fn save_provider<S: Store, C: Clock>(store: &S, clock: &C, name: &str) -> Result<(), StoreError>;
pub async fn save_model<S: Store, C: Clock>(store: &S, clock: &C, name: &str) -> Result<(), StoreError>;
pub enum GuidanceError { Empty, Store(StoreError) }
pub async fn save_guidance<S: Store, C: Clock>(store: &S, clock: &C, text: &str) -> Result<(), GuidanceError>; // text equal to DEFAULT_GUIDANCE (trimmed) is saved as the default
pub async fn reset_guidance<S: Store, C: Clock>(store: &S, clock: &C) -> Result<(), StoreError>;
// usecases/repos.rs
pub struct RepoRow { pub repo: RepoRef, pub taken: bool }      // taken: linked to a project, or a project already has its name
pub enum ListError { Host(HostError), Store(StoreError) }
pub async fn importable<S: Store + Repos, H: CodeHost>(store: &S, host: &H) -> Result<Vec<RepoRow>, ListError>;
pub enum ImportError { NameTaken, Read(HostError), Repo(RepoError) }
pub async fn import_and_read<S: Store + Repos, H: CodeHost, C: Clock>(store: &S, host: &H, clock: &C, repo: &RepoRef)
    -> Result<(EntityId, ReadReport), ImportError>;            // the CLI's order: name free → read once → create and link → read into the cache
pub async fn link_and_read<S: Store + Repos, H: CodeHost, C: Clock>(store: &S, host: &H, clock: &C, project: EntityId, repo: &RepoRef)
    -> Result<ReadReport, ImportError>;
// usecases/entities.rs
pub fn valid_name(name: &str) -> bool;                         // now also false when the name starts with '#' or '@'
// providers/choice.rs
pub enum ChoiceError { Unknown, Unsupported(ProviderKind), UnknownModel { valid: Vec<String> } }
pub fn provider_choice(name: &str) -> Result<ProviderKind, ChoiceError>;
pub fn model_choice(kind: ProviderKind, model: &str) -> Result<(), ChoiceError>;
pub struct Installed { pub kind: ProviderKind, pub found: bool, pub usable: bool, pub version: Option<String> }
pub fn installed_in(dirs: &[PathBuf]) -> Vec<Installed>;       // the three known kinds, always three rows; runs `--version` only for a usable kind that is found
```
A completion by hand uses the item's own note as `relation.message`, so undoing that note undoes it too. `conclude_item` on an item completed already is `NotCurrent`. No schema change: `relations` has no check that forbids it; an older binary reads the item as completed.

- [ ] **Step 1:** Contract cases in `store_contract.rs` for `conclude_claim` (stored and read back by `relations_touching`; unknown item → NotFound; `Supersedes` → Conflict; `from != to` → Conflict; same id twice → Conflict; NotFound wins over Conflict as in `supersede_claim`). Run: fail. Implement in `MemStore` and `SqliteStore`; contract passes in both.
- [ ] **Step 2:** Use-case tests with `MemStore` (`usecases/tests/item.rs`): `conclude_item` makes the task `ConcludedBy(itself)`, leaves the sidebar count one lower, refuses a decision (`NotATask`) and a replaced task (`NotCurrent`); `reopen_item` brings it back and a second call is `NothingToUndo`; `unreplace_item` on "Banco: Postgres" replaced by "Banco: SQLite" leaves both in effect; on an item replaced by its moved copy, the copy is retracted and the original is in effect in its old project; `retract_item` on the moved copy does the same (this is «Desfazer» after a move); `retract_item` is `Blocked` when another note replaced the item; `restore_item` after `retract_item` restores; `moving_into_a_merged_project_lands_in_the_survivor` (project "site" merged into "portal" after the list was read: `move_claim(.., to = site)` puts the item in "portal"); undoing the note of a hand-completed task reopens nothing wrongly (`undo_message` then `redo_message` round trip leaves it completed).
- [ ] **Step 3:** `settings.rs` tests: unset → `None` each; `save_guidance("  ")` → `Empty` and nothing written; saving the default text reads back `None`; `reset_guidance` reads back `None`; last write wins. `structure.rs`, `cli/model.rs`, `cli/main.rs` (`config`, `providers`) and `ui/compose.rs` read and write through these functions: afterwards the strings `"provider"`, `"model"`, `"default_prompt"` appear only in `settings.rs` (guard: a test in `core` greps `crates/*/src` outside tests).
- [ ] **Step 4:** `repos.rs` tests with `FakeHost`: `importable` marks a linked repository and one whose name is a project as `taken`; `import_and_read` with a failing first read creates nothing (`Read(e)`); with a taken name → `NameTaken` and no `gh` call; success returns the report of the second read; `link_and_read` on an unknown project → `Repo(NotAProject)`. `cli` `github import`/`link` call them; argv tests and end-to-end output unchanged.
- [ ] **Step 5:** `providers`: tests for `provider_choice` ("claude" ok; "opencode" → `Unsupported`; "x" → `Unknown`), `model_choice`, and `installed_in` over a temp dir with fake executables: three rows always; a fake `opencode` is `found`, not `usable`, and its `--version` was never run (the fake logs calls). `cli config` uses `provider_choice`/`model_choice`. `valid_name`: "#sede" and "@joão" are invalid; the CLI's sentence for `NameError::Invalid` becomes «O nome não pode começar com # nem com @, nem ter aspas ou quebra de linha.» with its test updated.
- [ ] **Step 6:** Gates. Commit `feat(core): concluir, reabrir, desfazer e refazer um item; ajustes e projetos a partir de repositórios como casos de uso`.

**What the owner may change:** decisions 1 and 2 (how by-hand completion and «Desfazer a troca» are recorded); the rule that a name cannot start with `#` or `@`.

### Task 5: navigation, and the frame of the project page

Follows boards `chat/10` (the drawer closes on choice) and `projeto/01` (header, empty state, writing field). The sections come in Task 6.

**Files:**
- Create: `crates/ui/src/screens/{mod.rs,project.rs}`, `crates/ui/src/nav.rs`, `crates/ui/src/view/{project.rs,shell.rs}`, `crates/ui/src/worker/pages.rs`, `crates/ui/src/i18n/project.rs`
- Modify: `crates/ui/src/{state.rs,events.rs,app.rs,scenes.rs,sample.rs,boards_test.rs,i18n.rs,theme.rs,lib.rs,worker.rs}`, `crates/ui/src/worker/quick.rs`, `crates/ui/src/view/{mod.rs,sidebar.rs,stream.rs,message.rs,composer.rs,actions.rs,result.rs}`

**Interfaces (consumes):** `Chat { shell, stream, composer }` (Task 1); `parts::*` (Task 2); `project_page`, `inbox_id`, `ProjectPage` (Task 3).

**Interfaces (produces):**
```rust
// state.rs
pub enum Screen { Fatal(OpenError), Chat, Project(Box<ProjectScreen>) }       // Task 11 adds Settings
pub struct State { /* … */ pub open_url: fn(&str) -> bool }                    // `xdg-open <url>`; tests record instead
// nav.rs — the only code that changes `State::screen`
pub enum Dest { Chat, ChatAt(MessageId), Inbox, Project(EntityId) }           // Tasks 10 and 11 add NewProject and Settings
pub fn go(s: &mut State, tx: &mut Tx, to: Dest);                              // closes the drawer and every overlay, asks the page, moves focus
pub fn escape(s: &mut State, tx: &mut Tx) -> bool;                            // closes the topmost open thing, else focuses the writing field
// screens/project.rs
pub struct ProjectScreen { pub id: EntityId, pub name: String, pub page: Option<ProjectPage>, pub asked: Option<Seq>, pub failed: bool,
                           pub sent_here: Option<MessageId> /* later tasks add fields */ }
pub fn landed(s: &mut State, seq: Seq, page: Option<ProjectPage>);            // drops a reply for another project or an older request
pub fn refresh(s: &mut State);                                                // asks the page again; called when the worker reports `Sidebar`
// worker.rs
Job::Project(EntityId)                    Event::Project(Seq, Option<Box<ProjectPage>>)
// view/shell.rs — what every non-fatal screen shares
pub(crate) fn frame(s: &State, t: &Theme, tr: &T, cx: &mut Cx<State>, main: El) -> El;   // sidebar or top bar, banner, `main`, the writing field
```
Rules.
- **Sidebar rows are destinations.** «Chat», «Notas sem projeto» and each project are focusable rows with role `link`, hover tint, and the selected tint on the one that is open (still no bar on the side, no weight change). Click or Enter calls `nav::go`. In the narrow window the drawer closes on choice and the focus goes to the page, not back to the drawer button. «Notas sem projeto» opens the same project page for the inbox entity (`inbox_id`): title «Notas sem projeto», folder icon, no repository line.
- **The writing field is on every screen** (`shell::frame`), one field for the window. On a project page its placeholder is «Escreva uma nota em {projeto}» and a note sent from it gets the project's tag appended, written by `compose_text::note_text` (so `#"água viva"`), unless the note already tags that project; on the inbox page nothing is appended. The note is captured through the same `Job::Send`; `ProjectScreen::sent_here` remembers it.
- **Events always reach the chat** (Task 1); with a project open, `Event::Sidebar` also calls `screens::project::refresh`.
- **The frame of the page:** `.page` (padding 0 24, column 640 centred, scrolls, fades at the edge it scrolls from); header `.page-head` (padding 32 0 16): icon 20 (book when a repository is linked, folder otherwise) + name in TITLE 20/32, wrapping to at most two lines; one meta line in SMALL muted with gap 16: «Criado em 02/12», then each linked repository as a link that opens `https://github.com/{dono}/{nome}` through `open_url`. Before the page lands: the name (from the sidebar row) and nothing else; if the read fails: `error_row` with the existing sentence «o banco de notas não respondeu» and «Tentar de novo». A project with no item: the `.empty` block (Task 6 adds the sections above it).
- **Keyboard.** `Esc` (`nav::escape`, wired in `on_key_capture` after the existing handlers): closes, in this order, the `#`/`@` list, the ⋯ menu, a dialog, the drawer; with none open, puts the caret in the writing field. The **stream is one Tab stop**: Tab from the sidebar lands on the newest message; ↑ ↓ move between messages (Home/End: first loaded / newest); Enter opens or closes that message's card; Tab from a message goes through that message's own controls (⋯, links, buttons) and then to the writing field; the controls of the other messages are not Tab stops. Shift+Tab from the writing field lands on the newest message. A focused message draws the focus ring around its body.
- `Ctrl Z` rule unchanged: it acts on cards only on the Chat screen, and on a project page only for the note in `sent_here`.

Sentences:

| Key | pt-BR | English |
|---|---|---|
| `write_in(project)` | Escreva uma nota em {projeto} | Write a note in {project} |
| `created_on(date)` | Criado em 02/12 | Created on Dec 2 |
| `no_items_title` | Nenhum item ainda | No items yet |
| `no_items_body(tag)` | Escreva uma nota aqui embaixo, ou no chat com {#projeto}. O ibid organiza o que ela diz e guarda aqui. | Write a note below, or in the chat with {#project}. ibid organizes what it says and saves it here. |
| `no_items_inbox` | As notas que o ibid não soube em que projeto guardar aparecem aqui. | Notes that ibid could not place in a project appear here. |
| `project_gone` | Este projeto não existe mais. | This project no longer exists. |

- [ ] **Step 1:** Worker test (`worker/tests.rs`): `Job::Project` reports `Event::Project` with the page; for an unknown id, `None`; it runs on the quick lane and a blocked model does not delay it.
- [ ] **Step 2:** Headless tests. `a_note_sent_before_leaving_the_chat_is_captured_or_put_back`: with a worker whose store is locked (the `BEGIN IMMEDIATE` rig of plan 3), type, Enter, `go(Project)`; release the lock → back on Chat the note is in the stream; second case, the store fails → the text is in the field again with «Não guardada», on the project page too. `clicking_a_project_opens_it_and_selects_its_row`; `in_the_narrow_window_choosing_a_destination_closes_the_drawer`; `the_inbox_row_opens_the_page_titled_notas_sem_projeto`; `a_note_written_on_a_project_page_is_tagged_with_it` (name with a space → `#"água viva"`; already tagged → not twice; inbox → untouched); `a_reply_for_a_project_already_left_is_dropped`; `escape_with_nothing_open_focuses_the_field`; `the_stream_is_one_tab_stop_and_arrows_walk_it` (56 messages: Tab count from the sidebar to the field is the newest message's controls + 1, not 56); `a_long_project_name_wraps_to_two_lines_and_stays_inside` at 720 and 1280; `a_selected_row_has_no_bar_on_its_side`.
- [ ] **Step 3:** Implement. Scenes `projeto-vazio` (frame 3 of `projeto/01`, without the GitHub section), `projeto-a-mao-vazio`, `sem-projeto`; `boards_test` entries for each, light and dark; they join the clipping walk at 720 and 1280 in both languages. Update the Tab walk test of plan 3 to the new order.
- [ ] **Step 4:** Gates. Snaps of the three scenes in both themes in the report. Commit `feat(ui): a barra lateral leva a cada projeto; o campo de escrever em toda tela; setas no fluxo`.

**What the owner may change:** `Esc` as the key that returns to the field; the stream as one Tab stop with arrows (the alternative: the ⋯ only on hover or focus); one field for the whole window; the tag appended to notes written on a project page; «Criado em» in the header.

### Task 6: the project page — sections, GitHub, states (option A)

Follows `projeto/01` and `projeto/02`.

**Files:**
- Create: `crates/ui/src/view/project/{sections.rs,row.rs,host.rs,sent.rs}` (with `view/project.rs` becoming `view/project/mod.rs`)
- Modify: `crates/ui/src/screens/project.rs`, `crates/ui/src/i18n/project.rs`, `crates/ui/src/{scenes.rs,sample.rs,boards_test.rs,theme.rs}`, `crates/ui/src/view/{result.rs,parts.rs}`

**Interfaces (consumes):** `ProjectScreen`, `nav::go`, `Dest::ChatAt` (Task 5); `ProjectPage`, `Section`, `SECTION_FIRST`, `SECTION_STEP` (Task 3); `Tag::Success`, `Button`, `error_row`, `key_hints` (Task 2); `Job::ReadHost`, `HostHealth` (plan 3).

**Interfaces (produces):**
```rust
// screens/project.rs — added fields
pub selected: Option<RowKey>, pub shown: HashMap<ClaimKind, usize> /* rows shown beyond SECTION_FIRST */,
pub past_open: HashSet<ClaimKind>, pub host_open: Option<ItemRef>, pub closed_open: bool
pub enum RowKey { Item(ClaimId), Host(ItemRef) }
pub fn rows(p: &ProjectScreen) -> Vec<RowKey>;                 // every row on screen, top to bottom: what ↑ ↓ walk
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool;
// view/project/row.rs — reused by the item panel's list and nothing else
pub(crate) fn item_row(t: &Theme, tr: &T, key: &str, line: &CardLine, look: RowLook) -> El;
pub(crate) struct RowLook { pub selected: bool, pub past: bool, pub stale: Option<String>, pub today: NaiveDate }
```
Rules.
- **Sections** in this order, each only when it has a row in any list: «Decisões», «Tarefas abertas», «Dúvidas», «Fatos», «Ideias». `.group` (margin-top 24); head in SMALL strong with a bottom divider: title, count of items in effect in mono 12/20, and at the end the links for what is no longer in effect («3 substituídas», «9 concluídas», «1 desfeita» — each count only when not zero). A section shows `SECTION_FIRST` rows; then «Mostrar mais N {tipo}», which shows all when N ≤ 50 and otherwise the next 50 (the label says how many it will add); with everything shown, «Mostrar menos».
- **Row** `.item`: min height 32, padding 4 8 with −8 side margin, radius 6; text BODY wrapping; meta at the end in SMALL muted, at most 40 % wide, ellipsis: for tasks «até 10/01 · Maria Fernanda…» or the person or «sem responsável» (existing words of the result card), for the others the date (`18/12`, «hoje»). Sub-line in SMALL muted when: it replaced something («substitui «Lançamento em fevereiro», de 02/12»); it is pending (tag «Pendente», «espera sua resposta a uma pergunta», link «responder no chat» → `Dest::ChatAt`); it may be outdated (warn tag with the existing sentence of the stale tag, ending «: possivelmente vencido»). Issue and PR references inside the text are chips. Hover is the hover tint, selected is the selected tint; nothing else changes.
- **No longer in effect**, opened by any of the three links: under the rows in effect, a sub-head «Não valem mais» and the rows in muted text, each with its tag («Substituída em 18/12» + «por «…»»; success tag «Concluída em 17/12» + «pela nota «…»» or «por você»; «Desfeita em 14/12», text struck through). The head link becomes «Esconder». Actions on these rows live in the item panel (Task 8), not here.
- **A note tagged with the project that was not organized**: one row above the sections: danger tag «Não organizada», the start of the note in quotes + «ficou sem organizar», link «ver no chat»; with several, «3 notas ficaram sem organizar».
- **Header, second meta line:** «37 itens valendo», the link «4 issues e 2 PRs abertos» (scrolls to the section) and «lidos há 12 min» (existing sentence; the oldest reading among the repositories). No repository: the link «Ligar a um repositório do GitHub» is drawn only from Task 10.
- **«Issues e PRs abertos»**, last section, only when a repository is linked: rows with the issue or PR icon, title, «2 itens» when items in effect cite it, the repository name when the project has more than one, and `#41` in mono at the end. Enter on a row opens under it the items that cite it (kind word in a 56 px column, then the text); Ctrl Enter opens `item.url` through `open_url`. Head end: «lidos há 12 min» and the button «Ler agora» (`Job::ReadHost`; `loading` while `host_asked`). States: never read → «ainda não lidos» and the line «Issues e PRs de {repo} ainda não foram lidos.»; reading for the first time → «lendo do GitHub» and «Aparecem aqui quando a leitura terminar. Dá para escrever enquanto isso.»; reading again → the list stays; the last reading failed → the list stays, and above it a row with the warn icon: the existing `host_sentence` for the cause + «A lista abaixo é a leitura de {quando}.», the button becomes «Tentar de novo» when `retry_helps`. «2 fecharam nesta semana» at the end opens those rows in muted text with their state.
- **Writing here.** After a note is sent from this page (`sent_here`), a `.quiet` line above the field: while organizing, spinner + the existing «Organizando · 3 s»; organized, the existing sentence of the compact result («Guardada como tarefa em …») + link «ver» (selects and scrolls to the new row, which gets the selected tint) + «Desfazer» with `Ctrl Z` when the key acts; failed, danger tag «Não organizada» + existing reason + «; a nota está guardada» + «Tentar de novo». The line leaves when another note is sent or the page is left.
- **Keyboard:** with the focus on the page (not in the field), ↑ ↓ walk `rows()` across sections and scroll the row into view; Enter on an item row selects it (Task 8 opens the panel); the field's hint row shows «↑ ↓ andar pelos itens · ↵ abrir», or «↵ itens que citam · Ctrl ↵ abrir no navegador» on an issue or PR row.
- **Narrow (below 960):** same column; the header keeps only the second meta line.

Sentences (kind words in the plural come from one function per kind and gender, like the existing singular ones):

| Key | pt-BR | English |
|---|---|---|
| section titles | Decisões · Tarefas abertas · Dúvidas · Fatos · Ideias · Issues e PRs abertos | Decisions · Open tasks · Questions · Facts · Ideas · Open issues and PRs |
| `in_effect(n)` | 37 itens valendo / 1 item valendo | 37 items in effect / 1 item in effect |
| `open_on_host(i, p)` | 4 issues e 2 PRs abertos | 4 open issues and 2 open PRs |
| `replaced_n(n, kind)` | 3 substituídas / 2 substituídos | 3 replaced |
| `completed_n(n)` | 9 concluídas | 9 completed |
| `undone_n(n, kind)` | 1 desfeita / 1 desfeito | 1 undone |
| `hide_past` | Esconder | Hide |
| `past_head` | Não valem mais | No longer in effect |
| `show_more(n, kind)` | Mostrar mais 6 decisões | Show 6 more decisions |
| `show_less` | Mostrar menos | Show less |
| `replaces_from(text, date)` | substitui «Lançamento em fevereiro», de 02/12 | replaces “Launch in February”, from Dec 2 |
| `pending_tag` / `pending_why` / `answer_in_chat` | Pendente / espera sua resposta a uma pergunta / responder no chat | Pending / waiting for your answer to a question / answer in chat |
| `replaced_by(text)` | por «…» | by “…” |
| `completed_by_note(text)` / `completed_by_you` | pela nota «…» / por você | by the note “…” / by you |
| `left_unorganized(text)` / `(n)` | «…» ficou sem organizar / 3 notas ficaram sem organizar | “…” was not organized / 3 notes were not organized |
| `see_in_chat_lc` / `see` | ver no chat / ver | see in chat / see |
| `cited_by(n)` | 2 itens / 1 item | 2 items / 1 item |
| `read_now` | Ler agora | Read now |
| `not_read_yet` / `not_read_yet_of(repo)` | ainda não lidos / Issues e PRs de {repo} ainda não foram lidos. | not read yet / Issues and PRs of {repo} have not been read yet. |
| `reading_host` / `reading_host_body` | lendo do GitHub / Aparecem aqui quando a leitura terminar. Dá para escrever enquanto isso. | reading from GitHub / They appear here when the reading ends. Writing works meanwhile. |
| `list_is_from(when)` | A lista abaixo é a leitura de hoje, 13h08. | The list below is the reading from today, 13:08. |
| `closed_this_week(n)` | 2 fecharam nesta semana | 2 closed this week |
| `note_is_saved` | a nota está guardada | the note is saved |
| hints | andar pelos itens · abrir · itens que citam · abrir no navegador | move through items · open · items that cite it · open in the browser |

- [ ] **Step 1:** Pure tests in `screens/project.rs`: `rows()` for board `projeto/01`'s page lists the unorganized row first, then each section's visible rows, then issues and PRs; opening "more" and "past" extends it in place; ↓ from the last decision lands on the first task.
- [ ] **Step 2:** Headless tests: `board_projeto_01_the_top` (keys for the header, the unorganized row, three sections with counts 9 / 14 / 5, the pending sub-line, the stale tag); `…_scrolled_to_issues`; `…_created_by_hand` (no GitHub section); `a_project_with_300_open_tasks_builds_few_rows` (300 tasks: the tree has 4 task rows; one press on «Mostrar mais 50 tarefas» → 54; ↓ pressed 60 times reaches row 54 and it is inside the viewport; frame build under 16 ms in release is checked by the controller, not asserted); `past_rows_open_under_the_ones_in_effect_and_say_why`; `a_failed_reading_keeps_the_list_and_says_when_it_was_read`; `read_now_asks_one_reading_and_shows_the_ring` (worker `idle()`: exactly one `Job::ReadHost`); `enter_on_an_issue_shows_the_items_that_cite_it` and Ctrl Enter calls `open_url` with the item's URL and nothing else; `a_note_sent_here_shows_its_result_above_the_field` (organizing → organized → «ver» selects the row; failed → «Tentar de novo»); `a_long_item_wraps_and_a_long_name_ends_in_an_ellipsis`; every state of `projeto/02` as a scene or an `EXTRAS` entry in the clipping walk, both languages, 720 and 1280.
- [ ] **Step 3:** Implement. Scenes `projeto`, `projeto-issues`, `projeto-a-mao`, `projeto-estreita` (use `--size 720x800`), `projeto-estados` (the sheet: past rows open, section fully open, reading failed, issue open, result line). `sample.rs` gains `project_01()` building the board's data through the core fakes.
- [ ] **Step 4:** Gates. Snaps beside the boards in the report. Commit `feat(ui): a tela do projeto com as seções por tipo, issues e PRs e o que não vale mais`.

**What the owner may change:** option B or C (only `view/project/` and `screens/project.rs` change; the core page stays); «Ideias» as a fifth section; 4 rows before «Mostrar mais» and steps of 50; one block «Não valem mais» instead of the board's two sub-heads; the green tag on «Concluída»; «Ler agora» on the section head; writing on the project page with the result in a line above the field.

### Task 7: «escolher projeto» and «Mover» — the project list

Follows `chat/09` (first half). The same list serves the item panel in Task 8.

**Files:**
- Create: `crates/ui/src/screens/picker.rs`, `crates/ui/src/view/picker.rs`, `crates/ui/src/i18n/picker.rs`
- Modify: `crates/ui/src/{state.rs,events.rs,nav.rs,worker.rs,scenes.rs,boards_test.rs}`, `crates/ui/src/worker/quick.rs`, `crates/ui/src/view/{mod.rs,result.rs}`

**Interfaces (consumes):** `move_claim`, `MoveError`, `create_project` (core); `retract_item` (Task 4); `Shell::projects`, `inbox_id` (Tasks 1, 3); `parts::{key_hints, field_box, error_row, Button, link}`.

**Interfaces (produces):**
```rust
// state.rs
pub struct State { /* … */ pub picker: Option<Picker>, pub moved: Option<Moved> }
// screens/picker.rs
pub struct Picker { pub claim: ClaimId, pub anchor: String /* key of the element it hangs from */, pub step: Step,
                    pub filter: TextEdit, pub selected: usize, pub asked: Option<Seq> }
pub enum Step { From { choices: Vec<(EntityId, String)> }, To { from: (EntityId, String) } }
pub enum Row { Project { id: EntityId, name: String, here: bool }, Create(String) }
pub fn open(s: &mut State, tx: &mut Tx, line: &CardLine, anchor: &str);       // two projects → Step::From, else Step::To
pub fn rows(p: &Picker, shell: &Shell, tr: &T) -> Vec<Row>;                    // pure: inbox first, then projects by name, filtered; `Create` when nothing matches
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool;
/// The 8 s after a move or a completion: what «Desfazer» takes back.
pub struct Moved { pub was: ClaimId, pub now: ClaimId, pub until: f64 /* frame clock */, pub what: Took }
pub enum Took { Move, Completion }                                             // Task 8 uses Completion
pub const UNDO_FOR: f64 = 8.0;
// worker.rs
pub enum MoveTo { Project(EntityId), New(String) }
Job::Move { claim: ClaimId, from: EntityId, to: MoveTo }      Event::Moved { seq: Seq, was: ClaimId, now: ClaimId }
Job::UndoItem(ClaimId)                                        // retract_item; reports Changed for the notes it touches
JobError::Move(MoveError)   JobError::Item(ItemError)
```
Rules.
- On each line of an **open** result card, at the end of the line's head: the link «escolher projeto» when the item is only in «Notas sem projeto», «Mover» otherwise; not on pending, replaced, completed or undone lines. It opens the list anchored under the link (above it when there is no room below), 320 wide (`.popup.is-floating`), with the focus in the filter.
- The list: filter row on top («Filtrar projetos»), then «Notas sem projeto» and the projects by name; the project the item is in carries «está aqui» in muted text at the end and cannot be chosen; the first row that can be chosen starts selected; more than 8 rows scroll under the filter (272 px, fade at the bottom); hints at the foot. Typing filters by the start of any word, accents and case folded; the first remaining row is selected. Nothing left: the note «Nenhum projeto com «relat».» and the row «Criar o projeto «relat»» (existing sentence), which creates the project and moves the item to it in one job (`MoveTo::New`; the worker creates, then moves; if the move fails the project stays and the row says so).
- **An item in two projects:** first the step «Este item está em notas e em api. Sai de qual?» with one row per project it is in and the hint «↵ seguir»; then the list with the section title «Sai de api e vai para», where the other project it is already in carries «já está aqui» and cannot be chosen; `Esc` in the second step goes back to the first.
- ↑ ↓ choose, Enter moves, `Esc` closes and returns the focus to the link; a click outside closes. `nav::escape` closes the picker before anything else.
- **Moved:** the card's line shows the new project; in place of the link, the button «Desfazer» for 8 s (`UNDO_FOR`, counted by the frame clock; `poll` asks for a wake at `until`), then the link «Mover» returns. «Desfazer» sends `Job::UndoItem(now)`. The sidebar counts follow (the worker reports `Sidebar` after both).
- **Not moved:** the line keeps its project and shows `error_row`: tag «Não movido», the reason, «Tentar de novo» (same destination). Reasons: store → «o item continua em {projeto}»; `NotCurrent` → «o item mudou enquanto a lista estava aberta»; `SameProject`/`NotInProject` → the same sentence as `NotCurrent` (the list was stale); name errors of `Create` → the existing project-name sentences.

Sentences:

| Key | pt-BR | English |
|---|---|---|
| `choose_project` / `move_item` | escolher projeto / Mover | choose project / Move |
| `filter_projects` | Filtrar projetos | Filter projects |
| `is_here` / `already_here` | está aqui / já está aqui | it is here / already here |
| `no_project_with(q)` | Nenhum projeto com «relat». | No project with “relat”. |
| `leaves_which(a, b)` | Este item está em notas e em api. Sai de qual? | This item is in notas and api. Which one does it leave? |
| `leaves_and_goes(a)` | Sai de api e vai para | Leaves api and goes to |
| hints | escolher · mover · seguir · fecha · volta | choose · move · continue · closes · back |
| `not_moved` | Não movido | Not moved |
| `still_in(project)` | o item continua em {projeto} | the item is still in {project} |
| `item_changed` | o item mudou enquanto a lista estava aberta | the item changed while the list was open |

- [ ] **Step 1:** Pure tests for `rows`: inbox first; the current project marked and skipped by the initial selection; "site" keeps two rows; "relat" gives only `Create("relat")`; a filter with accents ("agua") finds "água viva"; step `To` after `From` marks the other project «já está aqui».
- [ ] **Step 2:** Worker tests: `Job::Move` reports `Moved` then `Changed` for the note and `Sidebar`; `MoveTo::New` creates and moves; `moving_an_item_replaced_meanwhile_says_so_and_moves_nothing` (a second note replaces the item between opening and Enter → `Failed(JobError::Move(NotCurrent))`, the store has no new item); a destination merged meanwhile lands in the survivor and the card says the survivor's name; `Job::UndoItem` after a move puts the item back and the sidebar counts with it.
- [ ] **Step 3:** Headless tests: `board_09_the_list_over_a_result` (keys, the list inside the window at 1280 and at 720, anchored to the link); `typing_filters_and_enter_moves`; `an_item_in_two_projects_asks_which_it_leaves_first` and `Esc` steps back; `undo_stays_eight_seconds_then_the_link_returns` (advance the frame clock by 7.9 s and 8.1 s); `a_failed_move_keeps_the_line_and_offers_to_try_again`; `escape_returns_the_focus_to_the_link`; `with_the_list_open_ctrl_z_does_nothing_to_cards`.
- [ ] **Step 4:** Implement. Scenes `mover`, `mover-filtro`, `mover-criar`, `mover-muitos`, `mover-dois-1`, `mover-dois-2`, `movido`, `nao-movido`. Gates. Commit `feat(ui): escolher projeto e mover um item, com desfazer por 8 s`.

**What the owner may change:** the two-step question for an item in two projects; «Desfazer» for 8 s (and its lack of a key cap); creating a project from the list; the links only on the open card.

### Task 8: the item panel (option A, 384 px)

Follows `item/01`.

**Files:**
- Create: `crates/ui/src/screens/item.rs`, `crates/ui/src/view/item/{mod.rs,history.rs,actions.rs}`, `crates/ui/src/i18n/item.rs`
- Modify: `crates/ui/src/{state.rs,events.rs,nav.rs,worker.rs,scenes.rs,sample.rs,boards_test.rs}`, `crates/ui/src/worker/pages.rs`, `crates/ui/src/view/{mod.rs,shell.rs,result.rs}`, `crates/ui/src/view/project/mod.rs`, `crates/ui/src/screens/{project.rs,picker.rs}`

**Interfaces (consumes):** `item_page`, `ItemPage`, `ItemAction`, `Step`, `Who` (Task 3); `conclude_item`, `reopen_item`, `unreplace_item`, `retract_item`, `restore_item`, `ItemError` (Task 4); `Picker`, `Moved`, `Took`, `Job::UndoItem` (Task 7); `RowKey`, `rows` (Task 6); `Dest::ChatAt` (Task 5).

**Interfaces (produces):**
```rust
// state.rs
pub struct State { /* … */ pub panel: Option<ItemPanel> }
// screens/item.rs
pub struct ItemPanel { pub id: ClaimId, pub page: Option<ItemPage>, pub asked: Option<Seq>, pub acting: Option<(Seq, ItemAction)>,
                       pub error: Option<(ItemAction, JobError)>, pub origin_full: bool, pub back_to: String /* key that gets the focus on close */ }
pub fn open(s: &mut State, tx: &mut Tx, id: ClaimId, back_to: &str);
pub fn close(s: &mut State, tx: &mut Tx);
pub fn landed(s: &mut State, seq: Seq, page: Option<ItemPage>);
// worker.rs
Job::Item(ClaimId)                         Event::Item(Seq, Option<Box<ItemPage>>)
Job::ItemAct(ClaimId, ItemAction)          // Complete, Reopen, Unreplace, Undo, Redo; Move goes through the picker
```
Rules.
- **Where it opens.** Enter or a click on an item row of the project page; a click on the text of a line in an open result card (the text is a pressable region with role `link`; «abrir» on a compact result still opens the card). From Task 9, Enter on an item in the search list. With the panel open on a project page, ↑ ↓ keep walking the rows and the panel follows (hint «↑ ↓ o painel acompanha»). `Esc` closes it and returns the focus to the row or link it came from (`back_to`).
- **Where it sits.** At 960 px and above: a column of 384 at the right of the main area (`.split`), full height beside the page or stream and the writing field, with a left divider; the main column shrinks. Below 960: over the page, from the right edge, with the scrim behind and the strong shadow; the focus is trapped inside, as in the drawer.
- **Parts**, top to bottom: bar (48 high, padding 0 8 0 24, bottom divider): the kind word in SMALL strong, the state (muted «aberta» for a task in effect, «valendo» for the others, or a tag: «Substituída em 18/12», success «Concluída em 17/12», «Desfeita em 14/12», «Pendente»), a spacer, the `Esc` key cap and `icon_button` «Fechar o painel». Body (padding 24, scrolls): the item's text in 20/32 regular, wrapping whole (muted when no longer in effect, struck through when undone); a notice line when there is one; the facts grid (label column 80, gap 4 16): «Projeto»/«Projetos», «Pessoa»/«Pessoas», «Prazo» («até 15/01», or «era até 16/12» when no longer in effect), «Cita» (each cited issue or PR as a link opening its URL, followed by « · foi fechada/mesclado» from the existing words) — a row only when it has a value; «De onde veio»: the origin note on the fill-1 block (radius 6, padding 8 16), clamped at 72 px with «Mostrar tudo», then its date and time («Qui 11/12, 10h05», «Hoje, 13h58») and the link «Ver no chat» (`Dest::ChatAt`, which loads older pages until the note is in the stream and scrolls to it); «Histórico» (with « · 8 passos» when more than five): one row per `HistoryStep`, newest first, a 48 px column with the date or, for today, the time, then what happened and, in muted text under it, who. Foot (`.actions`: padding 8 24 16, top divider): one bordered small button per `ItemAction`, in the order core gives them. **No primary button in the panel.**
- **Notices:** may be outdated → warn tag «Possivelmente vencido» + «O PR 43, citado aqui, foi mesclado ontem às 19h02.»; replaced → «Não vale mais. No lugar dela:» + a link with the new item's text (opens that item in the panel); completed by a note → «Concluída pela nota» + link with the start of that note (`Dest::ChatAt`); by hand → «Concluída por você.»; undone → «Você desfez este item. A nota continua no chat.»; pending → «Espera sua resposta: «…»» + link «Responder no chat».
- **Actions:** «Concluir» → `ItemAct(Complete)`: the bar shows the success tag «Concluída agora», the text turns muted, and the foot shows only «Desfazer» with «some em 8 s» beside it (`State::moved` with `Took::Completion`; pressing it sends `ItemAct(Reopen)`); after 8 s the foot shows «Desfazer a conclusão». «Mover» opens the picker of Task 7 anchored to the button (button `pressed`). «Desfazer» → `ItemAct(Undo)`. «Desfazer a troca» (with «a anterior volta a valer» beside it) → `Unreplace`. «Desfazer a conclusão» → `Reopen`. «Refazer» → `Redo`. While one is in flight its button is `loading` and the others are disabled. Failure: the item stays as it was; a notice with a danger tag («Não concluída», «Não desfeita», «Não refeita», «Não movido») and the reason (store → «O banco de notas não respondeu. O item continua aberto.» / for the other actions «…O item continua como estava.»; `Blocked` → the existing sentence of a blocked undo/redo; `NotCurrent` → «O item mudou; o painel mostra como ele está agora.» and the page is asked again), and the button that failed reads «Tentar de novo».
- After any action, and on `Event::Sidebar`, the panel asks its page again; if the item no longer exists (`None`: its note was deleted forever) the panel closes.
- The history's last "nothing changed since" row of the board is not drawn; the newest step is in strong weight.

Sentences:

| Key | pt-BR | English |
|---|---|---|
| `state_open` / `state_in_effect` | aberta / valendo | open / in effect |
| `replaced_on(d)` / `undone_on(d)` | Substituída em 18/12 / Desfeita em 14/12 (gender by kind) | Replaced on Dec 18 / Undone on Dec 14 |
| `completed_now` | Concluída agora | Completed just now |
| `close_panel` | Fechar o painel | Close the panel |
| fact labels | Projeto · Projetos · Pessoa · Pessoas · Prazo · Cita | Project · Projects · Person · People · Due · Cites |
| `was_due(d)` | era até 16/12 | was due Dec 16 |
| `where_from` / `history` / `steps_n(n)` | De onde veio / Histórico / · 8 passos | Where it came from / History / · 8 steps |
| `see_in_chat` | Ver no chat | See in chat |
| `maybe_outdated` / `cited_closed(item, when)` | Possivelmente vencido / O PR 43, citado aqui, foi mesclado ontem às 19h02. | Possibly outdated / PR 43, cited here, was merged yesterday at 19:02. |
| `not_in_effect_instead` | Não vale mais. No lugar dela: | No longer in effect. In its place: |
| `completed_by_the_note` / `completed_by_you_full` | Concluída pela nota / Concluída por você. | Completed by the note / Completed by you. |
| `you_undid` | Você desfez este item. A nota continua no chat. | You undid this item. The note is still in the chat. |
| `waits_answer(q)` / `answer_in_chat_cap` | Espera sua resposta: «…» / Responder no chat | Waiting for your answer: “…” / Answer in chat |
| steps | Nota escrita · Guardada como {tipo} · Pergunta feita: «…» · Você respondeu «…» · Substituiu «…» · Substituída por «…» · Concluída · Conclusão desfeita · Desfeita · Refeita · Movida de {a} para {b} · {existing closed/merged sentence} | Note written · Saved as {kind} · Question asked: “…” · You answered “…” · Replaced “…” · Replaced by “…” · Completed · Completion undone · Undone · Redone · Moved from {a} to {b} |
| who | você · {existing `via`} · lido do GitHub às 19h14 | you · {`via`} · read from GitHub at 19:14 |
| actions | Concluir · Mover · Desfazer · Desfazer a troca · Desfazer a conclusão · Refazer | Complete · Move · Undo · Undo the replacement · Undo the completion · Redo |
| `earlier_back` / `gone_in_8` | a anterior volta a valer / some em 8 s | the earlier one is back in effect / goes away in 8 s |
| `not_completed` | Não concluída | Not completed |
| `store_item_open` / `store_item_same` | O banco de notas não respondeu. O item continua aberto. / O banco de notas não respondeu. O item continua como estava. | The notes database did not respond. The item is still open. / … The item is as it was. |
| `item_changed_panel` | O item mudou; o painel mostra como ele está agora. | The item changed; the panel shows it as it is now. |
| hint | o painel acompanha | the panel follows |

- [ ] **Step 1:** Worker tests: `Job::Item` reports the page (and `None` after a purge); each `ItemAct` writes through its use case and then reports `Changed` for the touched notes and `Sidebar`; a failing store reports `Failed(Some(seq), JobError::Item(Store(_)))` and writes nothing.
- [ ] **Step 2:** Headless tests: `board_item_01_on_the_project_page` (panel 384 wide, the list column narrower, every part's key present, the foot has exactly Concluir, Mover, Desfazer and no primary-filled button); `…_narrow_over_the_list` (720: scrim, focus trapped, `Esc` closes and the row has the focus again); `…_from_a_result_card_in_the_chat`; `arrows_walk_the_list_and_the_panel_follows`; one test per state of the sheet: two projects, replaced (link opens the new one), completed, undone with «Refazer», pending (no action button), long text (the body scrolls, the bar and the foot stay), eight steps; `completing_shows_undo_for_eight_seconds_then_the_reopen_action`; `a_failed_completion_keeps_the_item_open_and_offers_to_try_again`; `move_from_the_panel_uses_the_same_list`; `the_panel_closes_when_its_note_is_deleted_forever`; `see_in_chat_reaches_a_note_outside_the_loaded_page` (120 notes, origin is the 3rd).
- [ ] **Step 3:** Implement. Scenes `item`, `item-estreita`, `item-no-chat`, `item-dois-projetos`, `item-substituida`, `item-concluida`, `item-desfeita`, `item-pendente`, `item-longo`, `item-historico`, `item-mover`, `item-nao-concluida`, `item-concluida-agora`. Gates. Commit `feat(ui): o painel do item com a origem, o histórico e as ações de cada estado`.

**What the owner may change:** option B or C (only `view/item/` and where `shell.rs` places it); which actions each state offers (decisions 2 and 3); no primary action in the panel; where the panel opens from (decision 5); the history's wording and order.

### Task 9: search — `Ctrl K`

Follows `busca/01`.

**Files:**
- Create: `crates/ui/src/screens/palette.rs`, `crates/ui/src/view/palette.rs`, `crates/ui/src/worker/search.rs`, `crates/ui/src/i18n/palette.rs`
- Modify: `crates/ui/src/{state.rs,events.rs,nav.rs,app.rs,worker.rs,scenes.rs,boards_test.rs}`, `crates/ui/src/view/{mod.rs,sidebar.rs}`

**Interfaces (consumes):** `find`, `PaletteQuery`, `Found`, `hits` (Task 3); `nav::go`, `Dest` (Task 5); `screens::item::open` (Task 8); `parts::{scrim, key_hints, Tag}`.

**Interfaces (produces):**
```rust
// state.rs
pub struct State { /* … */ pub palette: Option<Palette>, pub recent: Vec<Recent> /* newest first, at most 5, this session */ }
pub enum Recent { Project(EntityId, String), Person(EntityId, String), Item(ClaimId, ClaimKind, String, Vec<String>) }
// screens/palette.rs
pub struct Palette { pub field: TextEdit, pub person: Option<(EntityId, String)>, pub found: Option<Found>, pub asked: Option<Seq>,
                     pub selected: usize, pub back_to: Option<String> }
pub enum Row { Go(Dest, /*label*/ String), Project(EntityId, String), Person(EntityId, String, usize), Item(Box<CardLine>), Recent(Recent) }
pub fn open(s: &mut State, tx: &mut Tx);        pub fn close(s: &mut State, tx: &mut Tx);
pub fn rows(p: &Palette, s: &State, tr: &T) -> Vec<(Option<String> /* section title before this row */, Row)>;   // pure
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool;
// worker.rs — a fourth lane, like the GitHub reader: only the newest pending query is run
Job::Find(PaletteQuery)                    Event::Found(Seq, Box<Found>)
```
Rules.
- **Opening:** `Ctrl K` from any screen but the fatal one (`on_key_capture`, before the other handlers; with the palette open the same key closes it), and the control «Buscar ou ir para» with its `Ctrl K` cap — a 32-high bordered row at the top of the sidebar and in the narrow top bar, drawn from this task on. The palette is `.popup.is-palette`: 640 wide (never wider than the window minus 32), 96 from the top, over a scrim, strong shadow; the focus is in its field and trapped; `Esc` or a click on the scrim closes and returns the focus to where it was.
- **Empty field:** section «Recentes» (what was opened through the palette in this session, newest first, at most 5; absent when there is none) and «Ir para»: Chat, «Notas sem projeto» with its open count, and — from their tasks on — «Novo projeto» and «Ajustes».
- **Typing:** every change of the text sends `Job::Find` and keeps showing the previous result until the new one lands; a reply whose `Seq` is not the last asked is dropped. Sections «Projetos», «Pessoas», «Itens» (with « · 46» when `total` is over the rows shown). Project row: icon, name, «projeto». Person row: icon, name, «12 itens». Item row: the kind word in a 64 px muted column, the text on one line with an ellipsis, then a tag when it is not simply in effect (neutral «Substituída», success «Concluída», neutral «Desfeita», neutral «Pendente», warn «possivelmente vencido») and its projects in muted text, at most 200 px. The parts of names and texts that `hits` returns are in strong weight; colour is only for the selected row. Rows no longer in effect are in muted text and come after the others (core's order). The list scrolls inside 416 px; the foot shows the hints and, at the end, «48 resultados» or «mais de 200 resultados» when `capped`.
- **Nothing found:** «Nada com «orçamento hostgator».» and under it the muted explanation.
- **Keys:** ↑ ↓ choose (wrapping), Enter opens, Tab jumps to the first row of the next section (Shift+Tab the previous). Enter on a project → `nav::go(Project)`; on a go-to row → its `Dest`; on an item → closes the palette and opens the item panel over the current screen; on a **person** → the person becomes a filter: a chip `@Nome` at the start of the field, the list shows «Itens de {pessoa} · 12», typed text narrows it, Backspace on an empty text removes the chip, and the hints change to «↵ abrir · ⌫ tira a pessoa do filtro · Esc fecha».

Sentences:

| Key | pt-BR | English |
|---|---|---|
| `find_control` | Buscar ou ir para | Search or go to |
| `find_placeholder` | Buscar itens, ir para um projeto ou pessoa | Search items, go to a project or person |
| sections | Recentes · Ir para · Projetos · Pessoas · Itens · Itens de {pessoa} | Recent · Go to · Projects · People · Items · Items of {person} |
| metas | projeto · pessoa · 12 itens | project · person · 12 items |
| tags | Substituída · Concluída · Desfeita · Pendente · possivelmente vencido | Replaced · Completed · Undone · Pending · possibly outdated |
| hints | escolher · abrir · próximo grupo · fecha · tira a pessoa do filtro | choose · open · next group · closes · removes the person from the filter |
| `results(n)` / `results_over` | 48 resultados / 1 resultado / mais de 200 resultados | 48 results / 1 result / more than 200 results |
| `nothing_with(q)` | Nada com «orçamento hostgator». | Nothing with “orçamento hostgator”. |
| `nothing_help` | A busca olha itens que valem e que não valem mais, projetos e pessoas. Ela acha começos de palavra: tente uma palavra mais curta. | Search looks at items in effect and no longer in effect, projects and people. It matches the start of words: try a shorter word. |

- [ ] **Step 1:** Pure tests for `rows`: empty field without recents starts at «Ir para»; with recents they come first; a `Found` with two projects, two people and five items yields three titled sections in order; Tab targets; a person filter titles the section with the name and count.
- [ ] **Step 2:** Worker tests (`worker/search.rs`): `a_slow_search_delays_neither_typing_nor_storing_a_note` (a store wrapper that blocks `search_text` on a channel: while it blocks, `Job::Send` reports `Captured`; ten `Job::Find` sent meanwhile produce, after release, the reply of the first and of the last only); a panic in `find` reports `Failed` and the lane keeps serving.
- [ ] **Step 3:** Headless tests: `board_busca_01_typing_mar` (three sections, the bold range of "mar" in "março", the two muted rows last with their tags); `…_the_empty_field`; `…_narrow` (720: the palette is inside the window with 16 px on each side); `nothing_found_says_what_was_searched`; `many_results_scroll_and_the_foot_counts_them`; `enter_on_a_person_makes_a_filter_and_backspace_removes_it`; `enter_on_an_item_opens_the_panel_over_the_current_screen`; `a_reply_for_an_older_query_is_dropped`; `ctrl_k_opens_from_the_project_page_and_escape_returns_the_focus`; `with_the_palette_open_typing_does_not_reach_the_writing_field`.
- [ ] **Step 4:** Implement. Scenes `busca`, `busca-vazia`, `busca-estreita`, `busca-nada`, `busca-muitos`, `busca-pessoa`, `busca-nao-valem`. Gates. Commit `feat(ui): busca com Ctrl K por itens, projetos e pessoas`.

**What the owner may change:** a person as a filter and not a page; items no longer in effect always listed, after the others; bold for the matching part; session-only recents; the 50/200 limits (in `core::palette`).

### Task 10: «Novo projeto» — by hand or from GitHub repositories

Follows `novo-projeto/01`. The same list, alone, is «Ligar repositórios» on the project page.

**Files:**
- Create: `crates/ui/src/screens/new_project.rs`, `crates/ui/src/view/new_project/{mod.rs,by_hand.rs,repos.rs}`, `crates/ui/src/i18n/new_project.rs`
- Modify: `crates/ui/src/{state.rs,events.rs,nav.rs,worker.rs,scenes.rs,boards_test.rs,testing.rs}`, `crates/ui/src/worker/host.rs`, `crates/ui/src/view/{mod.rs,sidebar.rs,project/mod.rs}`, `crates/ui/src/screens/palette.rs`

**Interfaces (consumes):** `importable`, `import_and_read`, `link_and_read`, `RepoRow`, `ListError`, `ImportError`, `valid_name` (Task 4); the existing `Job::CreateProject` and its `Created` event; `Backend::find_host`; `T::host_sentence`, `health::retry_helps`; `parts::{scrim, field_box, Button, key_hints, error_row}`; `nav::go`.

**Interfaces (produces):**
```rust
// state.rs
pub struct State { /* … */ pub new_project: Option<NewProject> }
// nav.rs
Dest::NewProject                                      // opens the dialog over the current screen
// screens/new_project.rs
pub enum Way { ByHand, FromRepos }
pub enum Purpose { Create, Link { project: EntityId, name: String } }       // Link: only the list, titled «Ligar repositórios»
pub enum Repos { Asking(Seq), Listed(Vec<RepoRow>), NoGh, NoAccount, Failed { why: HostError, at: DateTime<Utc> } }
pub struct NewProject { pub purpose: Purpose, pub way: Way, pub name: TextEdit, pub name_error: Option<NameError>,
                        pub repos: Option<Repos>, pub filter: TextEdit, pub marked: Vec<RepoRef> /* in the order marked */, pub selected: usize,
                        pub creating: Option<Seq>, pub not_made: Vec<(RepoRef, ImportError)>, pub back_to: Option<String> }
pub fn open(s: &mut State, tx: &mut Tx, purpose: Purpose);
pub fn visible(n: &NewProject) -> Vec<&RepoRow>;       // pure: the filter over owner/name, folded
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool;
// worker.rs — the three run on the GitHub reader's lane, the only one that calls `gh`
Job::Repos                                             Event::Repos(Seq, Result<Vec<RepoRow>, ReposError>)
pub enum ReposError { NoGh, Host(HostError), Store }
Job::Import(Vec<RepoRef>)                              Event::Imported { seq: Seq, made: Vec<(EntityId, String)>, not_made: Vec<(RepoRef, ImportError)> }
Job::Link { project: EntityId, repos: Vec<RepoRef> }   Event::Linked { seq: Seq, not_linked: Vec<(RepoRef, ImportError)> }
```
Rules.
- **Opening:** a row «Novo projeto» with the plus icon at the end of the project list in the sidebar; the go-to row in the search list; `Dest::NewProject`. («Criar o projeto «x»» in the `#` list and in the move list keeps creating at once with the typed name.) The dialog is `.dialog.is-wide`: 640 wide (the window minus 32 when narrower), over the scrim, focus trapped; `Esc` or «Cancelar» closes it and returns the focus; closing is refused while `creating`.
- **Title** «Novo projeto»; under it a segmented control (40 high, one Tab stop, ← → switch): «Criar à mão» | «A partir de repositórios do GitHub». It opens on «Criar à mão» with the focus in the name.
- **By hand:** label «Nome», field with the placeholder «Ex.: reforma da sede», help under it: «Notas vão para ele com # e o nome.», and once a name is typed «Notas vão para ele com {#nome}.» (the tag as `note_text` would write it). Errors, under the field with the error look, checked as the person types (`valid_name`) and again by core on create: starts with `#` or `@` → «O nome não pode começar com # nem com @. O # é só para marcar na nota.»; quotes or a line break → the existing sentence; taken → «Já existe o projeto «api».» + link «Ir para api» (closes the dialog and opens it); reserved → the existing sentence. Foot: «Cancelar» and the primary «Criar projeto» with the `↵` cap, disabled while the name is empty or invalid; while creating it is `loading` and the field is locked. Created: the dialog closes and the project opens (`nav::go(Project)`). Store failure: `error_row` «Não criado» + «o banco de notas não respondeu» + the primary reads «Tentar de novo».
- **From repositories:** choosing this way sends `Job::Repos` the first time (and never before: opening the dialog does not call `gh`). Text on top: «Lidos pelo `gh`. Cada repositório escolhido vira um projeto, e o ibid passa a ler as issues e os PRs dele. Nada é escrito no GitHub.» The pick list (`.pick`, 320 high): a filter row («Filtrar 81 repositórios») with the count at its end («81 repositórios», or «2 de 81» while filtering); rows with a checkbox, `dono/nome` in mono, and «já é um projeto» in muted text on rows that are `taken` (checked, disabled, not a stop for ↑ ↓). Typing filters; ↑ ↓ move; Space marks or unmarks; a click on the row does too. Foot: the count («Nenhum escolhido», «1 escolhido», «3 escolhidos»), «Cancelar», and the primary «Criar 3 projetos» with the `Ctrl ↵` cap (disabled «Criar projetos» with none marked). While creating: the list is locked and the primary is `loading`.
- **States of the list:** asking → spinner + «Lendo seus repositórios no GitHub»; filter with no match → «Nenhum repositório com «sede-nova». A lista traz os seus e os das organizações em que você está.»; no `gh` → «O programa `gh` não está instalado. O ibid lê o GitHub por ele. Instale o `gh` (cli.github.com), rode `gh auth login` num terminal e procure de novo.» + «Procurar o gh de novo»; `gh` without an account (the `HostError` the reader already treats so) → «O `gh` está sem conta. Rode `gh auth login` num terminal e procure de novo. Projetos criados à mão continuam funcionando.» + «Procurar de novo»; any other failure → the existing `host_sentence` + «Tentado às 14h20.» + «Tentar de novo» when `retry_helps`. Each button sends `Job::Repos` again.
- **Result:** every repository made → the dialog closes and the first project made (in the order marked) opens. Some not made → the dialog stays: those made now read «já é um projeto», each one not made keeps its mark and the list shows above it `error_row` «Não criado» + «{repo}: {reason}» (`NameTaken` → «já existe um projeto com esse nome»; `Read(e)` → `host_sentence`; store → existing), and the primary reads «Tentar de novo».
- **«Ligar repositórios»** (`Purpose::Link`): opened by the link «Ligar a um repositório do GitHub» in the header of a project with no repository and by «Ligar outro» after its repository links. No segmented control; text «Lidos pelo `gh`. O ibid passa a ler neste projeto as issues e os PRs dos repositórios escolhidos. Nada é escrito no GitHub.»; rows already linked to this project are checked and disabled with «já ligado»; primary «Ligar 2 repositórios» (`Ctrl ↵`). Done: the dialog closes and the page is asked again.

Sentences (not already quoted above in both languages):

| Key | pt-BR | English |
|---|---|---|
| `new_project` | Novo projeto | New project |
| ways | Criar à mão · A partir de repositórios do GitHub | Create by hand · From GitHub repositories |
| `name_label` / `name_example` | Nome / Ex.: reforma da sede | Name / E.g. office renovation |
| `name_help` / `name_help_tag(tag)` | Notas vão para ele com # e o nome. / Notas vão para ele com {#nome}. | Notes go to it with # and the name. / Notes go to it with {#name}. |
| `name_no_marks` | O nome não pode começar com # nem com @. O # é só para marcar na nota. | The name cannot start with # or @. The # is only for tagging in a note. |
| `project_exists(n)` / `go_to(n)` | Já existe o projeto «api». / Ir para api | The project “api” already exists. / Go to api |
| `create_project` / `create_n(n)` / `create_projects` | Criar projeto / Criar 3 projetos · Criar 1 projeto / Criar projetos | Create project / Create 3 projects · Create 1 project / Create projects |
| `cancel` | Cancelar | Cancel |
| `repos_intro` | Lidos pelo `gh`. Cada repositório escolhido vira um projeto, e o ibid passa a ler as issues e os PRs dele. Nada é escrito no GitHub. | Read through `gh`. Each chosen repository becomes a project, and ibid starts reading its issues and PRs. Nothing is written to GitHub. |
| `filter_repos(n)` / `repos_n(n)` / `n_of(a, b)` | Filtrar 81 repositórios / 81 repositórios / 2 de 81 | Filter 81 repositories / 81 repositories / 2 of 81 |
| `already_project` / `already_linked` | já é um projeto / já ligado | already a project / already linked |
| `chosen(n)` | Nenhum escolhido / 1 escolhido / 3 escolhidos | None chosen / 1 chosen / 3 chosen |
| `reading_repos` | Lendo seus repositórios no GitHub | Reading your repositories on GitHub |
| `no_repo_with(q)` | Nenhum repositório com «sede-nova». A lista traz os seus e os das organizações em que você está. | No repository with “sede-nova”. The list has yours and those of the organizations you are in. |
| `no_gh_dialog` / `look_gh_again` | O programa `gh` não está instalado. O ibid lê o GitHub por ele. Instale o `gh` (cli.github.com), rode `gh auth login` num terminal e procure de novo. / Procurar o gh de novo | The `gh` program is not installed. ibid reads GitHub through it. Install `gh` (cli.github.com), run `gh auth login` in a terminal and look again. / Look for gh again |
| `gh_no_account` / `look_again` | O `gh` está sem conta. Rode `gh auth login` num terminal e procure de novo. Projetos criados à mão continuam funcionando. / Procurar de novo | `gh` has no account. Run `gh auth login` in a terminal and look again. Projects created by hand keep working. / Look again |
| `tried_at(t)` | Tentado às 14h20. | Tried at 14:20. |
| `not_created` / `name_in_use` | Não criado / já existe um projeto com esse nome | Not created / a project with that name already exists |
| `link_title` / `link_intro` / `link_n(n)` | Ligar repositórios / Lidos pelo `gh`. O ibid passa a ler neste projeto as issues e os PRs dos repositórios escolhidos. Nada é escrito no GitHub. / Ligar 2 repositórios · Ligar 1 repositório | Link repositories / Read through `gh`. ibid starts reading in this project the issues and PRs of the chosen repositories. Nothing is written to GitHub. / Link 2 repositories · Link 1 repository |
| `link_a_repo` / `link_another` | Ligar a um repositório do GitHub / Ligar outro | Link to a GitHub repository / Link another |
| hints | escolher · marcar · criar · fecha | choose · mark · create · closes |

- [ ] **Step 1:** Worker tests with `TestHost` (never the real `gh`; the trap log stays empty): `Job::Repos` with no host → `NoGh`; lists with `taken`; `Job::Import` of three where the second fails its first read → `made` has two in the marked order, `not_made` one, and no project exists for the failed one; `Job::Link` links and reads; the three run on the reader's lane and a note sent meanwhile is captured at once; no job of this task reaches `gh` before the person chooses the second way or presses a button (assert zero `TestHost` calls after opening the dialog).
- [ ] **Step 2:** Headless tests: `board_novo_projeto_by_hand` (640 wide, one primary in the whole window while it is open, the field behind is inert); `a_name_starting_with_hash_says_why_and_disables_create`; `a_taken_name_offers_to_go_to_that_project`; `creating_opens_the_new_project`; `board_novo_projeto_the_repo_list` (filter count, a `taken` row checked and skipped by ↓); `space_marks_and_the_button_counts`; `ctrl_enter_creates_and_opens_the_first`; `a_partial_failure_keeps_the_dialog_and_names_what_was_not_made`; one test per list state (asking, no match, no gh, no account, failed with the time); `the_dialog_cannot_close_while_creating`; `link_repositories_shows_only_the_list_and_marks_the_linked`; narrow 720×480: the dialog and its foot stay inside the window and the list shrinks first.
- [ ] **Step 3:** Implement. Scenes `novo-projeto`, `novo-projeto-nome-errado`, `novo-projeto-existe`, `novo-projeto-github`, `novo-projeto-escolhidos`, `novo-projeto-lendo`, `novo-projeto-sem-gh`, `novo-projeto-sem-conta`, `novo-projeto-falhou`, `novo-projeto-parcial`, `ligar-repositorios`. Gates; the `github` crate's argv tests pass untouched. Commit `feat(ui): novo projeto à mão ou a partir de repositórios do GitHub, e ligar repositórios a um projeto`.

**What the owner may change:** «Criar à mão» as the first way's name (the board says «Criar»); the segmented control switched by ← → and not by Tab; repository rows with the name only (decision 9); the link «Entrar pelo navegador» left out until the browser login exists; `#` and move lists creating at once without this dialog; where «Ligar repositórios» is opened from.

### Task 11: «Ajustes», the model menu, the first run, and the banners that waited for them

Follows `ajustes/01-02`, `chat/09` (second half), `chat/11`, and the banners of `chat/07` and `chat/10`.

**Files:**
- Create: `crates/ui/src/screens/settings.rs`, `crates/ui/src/view/settings/{mod.rs,model.rs,guidance.rs,github.rs,data.rs}`, `crates/ui/src/view/{model_menu.rs,first_run.rs}`, `crates/ui/src/worker/detect.rs`, `crates/ui/src/i18n/settings.rs`
- Modify: `crates/ui/src/{state.rs,events.rs,nav.rs,app.rs,worker.rs,compose.rs,health.rs,scenes.rs,boards_test.rs,testing.rs}`, `crates/ui/src/worker/{quick.rs,organizer.rs}`, `crates/ui/src/view/{mod.rs,sidebar.rs,banner.rs,composer.rs,stream.rs}`, `crates/ui/src/screens/palette.rs`

**Interfaces (consumes):** `usecases::settings::*`, `GuidanceError`, `providers::{installed_in, Installed, provider_choice, model_choice, models, DEFAULT_MODEL}` (Task 4); `prompt::DEFAULT_GUIDANCE`; `ProviderHealth`, `HostHealth`, `Banner` (plan 3); `Repos::linked_repos`/`last_read`; `Job::ReadHost`; `State::open_folder`; `parts::*`.

**Interfaces (produces):**
```rust
// state.rs
pub enum Screen { Fatal(OpenError), Chat, Project(Box<ProjectScreen>), Settings(Box<SettingsScreen>) }
pub struct State { /* … */ pub installed: Option<Vec<Installed>>, pub guidance: Guidance, pub model_menu: bool, pub first_run: Option<FirstRun> }
pub enum FirstRun { Chosen { provider: String, model: String }, NoneInstalled }      // only in the session where the first choice was made
/// The guidance text outlives the screen: leaving Ajustes with a change does not drop it.
pub struct Guidance { pub field: TextEdit, pub saved: Option<String> /* None = the default */, pub status: GuidanceStatus }
pub enum GuidanceStatus { Same, Changed, Saving(Seq), SavedNow, NotSaved }
// nav.rs
Dest::Settings
// screens/settings.rs
pub struct SettingsScreen { pub data: Option<SettingsData>, pub asked: Option<Seq>, pub looking: bool }
pub struct SettingsData { pub provider: Option<String>, pub model: Option<String>, pub guidance: Option<String>,
                          pub repos: Vec<(RepoRef, Option<DateTime<Utc>>)>, pub db: PathBuf, pub db_bytes: Option<u64> }
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool;        // Ctrl S saves the guidance, only on this screen
// worker.rs
Job::Settings                              Event::Settings(Seq, Box<SettingsData>)
Job::Detect                                Event::Installed(Vec<Installed>)      // on a short-lived thread, like Thumbs: it runs `--version`
Job::SaveProvider(String)  Job::SaveModel(String)  Job::SaveGuidance(Option<String> /* None = default */)
Event::Saved(Seq, Setting)                 pub enum Setting { Provider, Model, Guidance }
JobError::Setting(Setting)
Job::FirstRun                              Event::FirstRun(FirstRun)             // sent once after loading, only when no provider is saved
// Backend
fn installed(&self) -> Vec<Installed>;     // AppBackend: installed_in(PATH dirs); TestBackend: a list the test sets
fn db_bytes(&self) -> Option<u64>;
```
Rules.
- **Opening:** a row «Ajustes» with the gear icon at the bottom of the sidebar, above the status line; the go-to row in the search list; every «Abrir ajustes» link or button. `Screen::Settings` uses the same frame (sidebar, banner, writing field).
- **The page:** `.page .settings`, column 640, title «Ajustes» (20/32), four sections each with a top divider and padding 24 0: a title in strong weight, a muted explanation, then lines whose label column is 128 wide.
- **Modelo.** Explanation: «O programa que organiza as notas. Ele recebe cada nota com as ferramentas desligadas e só devolve texto.» One row per known program (`State::installed`; asked by `Job::Detect` when the screen opens, spinner row «Procurando os programas instalados» until it lands): a radio, the product name, and in muted text «instalado · {versão}» or «não instalado». Claude Code can be selected when found. The programs that are not `usable` have a disabled radio and the line «o ibid não usa: as ferramentas dele não podem ser desligadas». Selecting saves at once (`Job::SaveProvider`, and `SaveModel(DEFAULT_MODEL)` when no model is saved). Line «Modelo»: a bordered button with the model's name and the down icon, opening a menu of `models(kind)` with «atual» on the saved one; beside it, muted: «vale a partir da próxima nota; também muda no campo de escrever». Button «Procurar de novo» (`Job::Detect`, `loading` meanwhile) at the end of the section. No usable program found: warn tag «Nenhum instalado» + «As notas ficam guardadas, sem organizar, até o Claude Code ser instalado.» Under the rows, when `ProviderHealth` is not `Ready`, one status row with the plan 3 sentence for that state, including its command (this is where «rode `claude` num terminal» now lives).
- **Orientações.** Explanation: «Um texto seu que vai junto com cada nota, para guiar como o ibid organiza. Vale para todos os projetos.» A text area 192 high (`field_box` with `area`), scrolling inside, holding the saved text or `DEFAULT_GUIDANCE`. Under it one row: the status at the left, then the link «Restaurar o padrão» (only when the field differs from the default; it puts the default text in the field and does not save), then the bordered button «Guardar» with the `Ctrl S` cap — enabled only when the field differs from what is saved and is not empty. Status: nothing when equal to the saved text; «Mudou; ainda não guardado»; spinner + «Guardando»; check icon in the success colour + «Guardado agora. Vale a partir da próxima nota.»; failure: danger tag «Não guardado» + «o banco de notas não respondeu» and the button reads «Tentar de novo» — the field keeps the text. Empty field: «As orientações não podem ficar vazias. Para voltar ao texto original, use Restaurar o padrão.» The text survives leaving the screen (`State::guidance`); it does not survive closing the window, and closing does not ask.
- **GitHub.** Explanation: «O ibid só lê issues e PRs dos repositórios ligados aos seus projetos. Nada é escrito, comentado ou fechado no GitHub.» Then by `HostHealth`: no `gh` → neutral tag «Sem gh» + «O programa `gh` não está instalado. Projetos criados à mão funcionam sem ele. Para instalar: cli.github.com» + «Procurar de novo»; without an account → warn tag «Sem conta» + «O `gh` está instalado, mas sem conta. Rode `gh auth login` num terminal.» + «Procurar de novo»; otherwise the line «Lido pelo `gh`», then «Repositórios» with the button «Ler agora» at its end and one row per linked repository: `dono/nome` in mono and, muted, «lido há 12 min» / «lendo» / «não respondeu às 14h20 · lido às 13h08» / «ainda não lido». No repository linked: «Nenhum repositório ligado. Para ligar, abra um projeto ou crie um a partir de repositórios.» Both «Procurar de novo» and «Ler agora» send `Job::ReadHost`. Repositories are not linked or unlinked here.
- **Dados.** Explanation: «Todas as notas ficam num arquivo só, nesta máquina.» (the implementer reads `attach.rs`: if the images are kept in a folder beside that file, the sentence ends «…, com as imagens numa pasta ao lado.» / "…, with the images in a folder beside it."; otherwise it ends where shown). Lines «Arquivo» (the path in mono, selectable, wrapping anywhere) and «Tamanho» («48 MB», one decimal below 10 MB, «menos de 1 MB» below that), and the button «Abrir a pasta» (existing `open_folder`; its existing failure sentence).
- **Applying a change.** After `SaveProvider`/`SaveModel` the worker tells the organizer to find the model again before its next note (it drops what it cached; the existing `Event::Provider` then reaches the shell). The note being organized ends with the model it started with: its card says so in «Sonnet via Claude Code», as stored. `SaveGuidance` needs nothing: core reads the setting for each note.
- **The model menu in the writing field** (`view/model_menu.rs`): at the left of the field's foot row, a plain small button with the model's name and the down icon («Sonnet ▾»), `pressed` while open. The menu (320, above the button): section title with the program's name, one row per model with «atual» on the current, a divider, the row «Abrir ajustes». ↑ ↓ and Enter; `Esc` closes to the button. Choosing sends `Job::SaveModel`. If a note is being organized when it opens, a note row under the list: «A troca vale para a próxima nota. A que está sendo organizada continua com {modelo}.» With no program configured or found the button reads «Escolher modelo» and the menu holds only the note «Nenhum programa de modelo configurado. As notas ficam guardadas, sem organizar.» and «Abrir ajustes».
- **First run** (`Job::FirstRun`, sent once after the chat loads when no provider is saved; it runs detection off the quick lane): Claude Code found → the worker saves it with `DEFAULT_MODEL` and reports `Chosen`; the stream shows at its top a card (the `.result` frame, neutral tag «Primeira abertura»): «As notas vão ser organizadas pelo Claude Code, com o modelo Sonnet.» + link «Trocar nos ajustes». Not found → `NoneInstalled`: warn tag «Primeira abertura» + «O Claude Code não está instalado. As notas ficam guardadas, sem organizar, até ele ser instalado.» + button «Procurar de novo» (`Job::FirstRun` again) + link «Abrir ajustes». The writing field works in both cases; the empty-chat text of plan 3 stays under the card. The card is gone the next time the window opens. Notes sent with no program keep the plan 3 line for a waiting note.
- **Banners.** The banner for `NotConfigured`, `Missing` and `LoggedOut` keeps its first sentence and its action becomes the bordered button «Abrir ajustes» (the terminal command leaves the banner and is in Ajustes › Modelo). `Offline` and `NoAnswer` keep their plan 3 banner. In the sidebar's status line, when the last GitHub reading failed for lack of network: «Sem rede · issues e PRs lidos às 14h18» (when never read: «Sem rede · issues e PRs ainda não lidos»); with no `gh` or no account the status line becomes a link to Ajustes. There is no GitHub banner.

Sentences (not already quoted above in both languages):

| Key | pt-BR | English |
|---|---|---|
| `settings` / `open_settings` | Ajustes / Abrir ajustes | Settings / Open settings |
| section titles | Modelo · Orientações · GitHub · Dados | Model · Guidance · GitHub · Data |
| `model_intro` | O programa que organiza as notas. Ele recebe cada nota com as ferramentas desligadas e só devolve texto. | The program that organizes the notes. It receives each note with its tools turned off and only returns text. |
| `installed_v(v)` / `not_installed` | instalado · {versão} / não instalado | installed · {version} / not installed |
| `not_used` | o ibid não usa: as ferramentas dele não podem ser desligadas | ibid does not use it: its tools cannot be turned off |
| `looking_programs` | Procurando os programas instalados | Looking for the installed programs |
| `model_label` / `current` / `model_applies` | Modelo / atual / vale a partir da próxima nota; também muda no campo de escrever | Model / current / applies from the next note on; also changes in the writing field |
| `none_installed` / `none_installed_body` | Nenhum instalado / As notas ficam guardadas, sem organizar, até o Claude Code ser instalado. | None installed / Notes are saved, not organized, until Claude Code is installed. |
| `guidance_intro` | Um texto seu que vai junto com cada nota, para guiar como o ibid organiza. Vale para todos os projetos. | A text of yours that goes with each note, to guide how ibid organizes. It applies to all projects. |
| `restore_default` / `save` | Restaurar o padrão / Guardar | Restore the default / Save |
| statuses | Mudou; ainda não guardado · Guardando · Guardado agora. Vale a partir da próxima nota. · Não guardado | Changed; not saved yet · Saving · Saved just now. Applies from the next note on. · Not saved |
| `guidance_empty` | As orientações não podem ficar vazias. Para voltar ao texto original, use Restaurar o padrão. | The guidance cannot be empty. To go back to the original text, use Restore the default. |
| `github_intro` | O ibid só lê issues e PRs dos repositórios ligados aos seus projetos. Nada é escrito, comentado ou fechado no GitHub. | ibid only reads issues and PRs of the repositories linked to your projects. Nothing is written, commented on or closed on GitHub. |
| `no_gh_tag` / `no_gh_settings` | Sem gh / O programa `gh` não está instalado. Projetos criados à mão funcionam sem ele. Para instalar: cli.github.com | No gh / The `gh` program is not installed. Projects created by hand work without it. To install: cli.github.com |
| `no_account_tag` / `no_account_settings` | Sem conta / O `gh` está instalado, mas sem conta. Rode `gh auth login` num terminal. | No account / `gh` is installed, but has no account. Run `gh auth login` in a terminal. |
| `read_through_gh` / `repositories` | Lido pelo `gh` / Repositórios | Read through `gh` / Repositories |
| repo states | lido há 12 min · lendo · não respondeu às 14h20 · lido às 13h08 · ainda não lido | read 12 min ago · reading · did not respond at 14:20 · read at 13:08 · not read yet |
| `no_repos_linked` | Nenhum repositório ligado. Para ligar, abra um projeto ou crie um a partir de repositórios. | No repository linked. To link one, open a project or create one from repositories. |
| `data_intro` | Todas as notas ficam num arquivo só, nesta máquina. | All notes are in a single file, on this machine. |
| `file_label` / `size_label` / `under_1mb` | Arquivo / Tamanho / menos de 1 MB | File / Size / less than 1 MB |
| `switch_note(m)` | A troca vale para a próxima nota. A que está sendo organizada continua com {modelo}. | The change applies to the next note. The one being organized continues with {model}. |
| `choose_model` / `no_program_note` | Escolher modelo / Nenhum programa de modelo configurado. As notas ficam guardadas, sem organizar. | Choose model / No model program configured. Notes are saved, not organized. |
| `first_run` / `first_chosen(p, m)` / `switch_in_settings` | Primeira abertura / As notas vão ser organizadas pelo Claude Code, com o modelo Sonnet. / Trocar nos ajustes | First run / Notes will be organized by Claude Code, with the Sonnet model. / Change in settings |
| `first_none` | O Claude Code não está instalado. As notas ficam guardadas, sem organizar, até ele ser instalado. | Claude Code is not installed. Notes are saved, not organized, until it is installed. |
| `no_network_read_at(t)` / `no_network_never` | Sem rede · issues e PRs lidos às 14h18 / Sem rede · issues e PRs ainda não lidos | No network · issues and PRs read at 14:18 / No network · issues and PRs not read yet |

- [ ] **Step 1:** Worker tests: `Job::Settings` reports what is saved and the repositories with their readings; `Job::Detect` runs off the quick lane (a detection that blocks does not delay `Job::Send`); `SaveProvider("opencode")` is refused (`JobError::Setting(Provider)`) and nothing is written; `a_model_changed_during_a_call_applies_to_the_next_note` (the scripted model is blocked on note 1; `SaveModel("opus")`; release → note 1's items carry `sonnet`, note 2's carry `opus`); `SaveGuidance` with a failing store reports `Failed` and the setting is unchanged; `guidance_saved_during_a_call_is_used_by_the_next_note` (the prompt the fake structurer received for note 2 contains the new text, for note 1 the old); `Job::FirstRun` with Claude in the fake list saves provider and model and reports `Chosen`; with an empty list saves nothing and reports `NoneInstalled`; with a provider already saved does nothing.
- [ ] **Step 2:** Headless tests: `board_ajustes_01` (four sections, label column 128, no primary button on the page other than «Enviar»); `an_unusable_program_cannot_be_selected_and_says_why`; `choosing_a_model_in_settings_and_in_the_field_shows_the_same_current`; `guidance_save_states` (changed → saving → saved now; failure keeps the text and offers «Tentar de novo»; empty disables the button and says why); `restore_default_fills_the_field_and_does_not_save`; `ctrl_s_saves_only_on_the_settings_screen`; `the_guidance_text_survives_leaving_the_screen`; `github_section_states` (no gh, no account, three repositories in three states, none linked); `the_model_menu_says_the_change_waits_for_the_next_note`; `with_no_program_the_field_offers_to_choose_one`; `board_11_first_run_chosen` and `…_none_installed` (the field still accepts a note in both); `the_logged_out_banner_opens_settings` (and no command text in the banner); `the_status_line_says_no_network_and_when_it_was_read`; every new state in the clipping walk at 720 and 1280, both languages.
- [ ] **Step 3:** Implement. Scenes `ajustes`, `ajustes-estreita`, `ajustes-nenhum-programa`, `ajustes-orientacoes-mudou`, `ajustes-orientacoes-guardado`, `ajustes-orientacoes-falhou`, `ajustes-sem-gh`, `ajustes-sem-conta`, `modelo-menu`, `modelo-menu-organizando`, `modelo-sem-programa`, `primeira-abertura`, `primeira-abertura-nenhum`, `rodape-sem-rede`; the plan 3 scenes `deslogado`, `sem-modelo`, `sem-programa` change (the button) — say so in the report with before and after.
- [ ] **Step 4:** Gates. Commit `feat(ui): ajustes de modelo, orientações e GitHub; menu de modelo no campo; primeira abertura`.

**What the owner may change:** «Guardar/Guardado» against the board's «Salvar/Salvo»; «Restaurar o padrão» not saving by itself; selecting a program saving at once while the guidance waits for the button; the other programs listed but not selectable; no test call and no install commands (decisions 7, 8); the first-run card's text and that it shows once; no question on closing the window with unsaved guidance; «Dados» without counts; the terminal command moved from the banner to Ajustes.

### Task 12: «Cancelar» an organization, and no model process left behind

Follows `chat/08` (second half). One mechanism serves the person's cancel and the window closing.

**Files:**
- Modify: `crates/core/src/{ports.rs,model.rs}`, `crates/core/src/usecases/{structure.rs,upkeep.rs,mod.rs}`, `crates/core/src/usecases/tests/{structure.rs,upkeep.rs}`, `crates/core/src/testing/{mem_store.rs,store_contract.rs,fake_structurer.rs}`, `crates/store-sqlite/src/store.rs`, `crates/providers/src/{cli.rs,lib.rs}`, `crates/github/src/{run.rs,lib.rs}`, `crates/cli/src/messages.rs`, `crates/ui/src/{worker.rs,events.rs,compose.rs,health.rs,i18n.rs,scenes.rs,boards_test.rs,testing.rs}`, `crates/ui/src/worker/{organizer.rs,host.rs}`, `crates/ui/src/view/{message.rs,result.rs}`

**Interfaces (consumes):** `structure_message`, `retryable`, `stalled`, `mark_internal` (Task 1); `cli::run_raw`/`kill_group` and the same loop in `github/src/run.rs`; `Job::Retry`; `STILL_AFTER`.

**Interfaces (produces):**
```rust
// core ports.rs — a flag, no I/O
#[derive(Clone, Default)] pub struct Cancel(Arc<AtomicBool>);
impl Cancel { pub fn cancel(&self); pub fn cancelled(&self) -> bool; pub fn clear(&self); }
StructurerError::Cancelled          HostError::Cancelled
// core model.rs
StructureFailure::Cancelled         // stored as a new word, no schema change (as `Internal` was)
// core usecases
StructureOutcome::Cancelled { message: MessageId }          // nothing was written; the note is still Waiting
pub async fn mark_cancelled<S: Store, C: Clock>(store: &S, clock: &C, id: MessageId) -> Result<(), StoreError>; // upkeep.rs: Unstructured(Cancelled), only if still Waiting
// providers / github
impl CliStructurer { pub fn with_cancel(self, c: Cancel) -> Self; }     impl Model { pub fn with_cancel(self, c: Cancel) -> Self; }
impl GhHost { pub fn with_cancel(self, c: Cancel) -> Self; }
// ui worker.rs
Job::Cancel(MessageId)              // handled by the worker handle itself, not queued behind other jobs
impl Worker { pub fn cancel(&self, id: MessageId); }
// ui state: Stream gains `cancelling: HashSet<MessageId>`
```
Rules.
- **The runner** (`providers/cli.rs` and `github/run.rs`, same change in both): in the wait loop, after `try_wait` found the child still running and before the deadline check, a set flag kills the process group (the existing `kill_group`), reaps the child and returns `Cancelled`. A child that has already exited is always read: the flag is looked at only while waiting. No new `gh` argument, no new program.
- **Core:** `structure_message` maps `StructurerError::Cancelled` to `StructureOutcome::Cancelled` and writes nothing. `retryable` accepts `Unstructured(Cancelled)`; `stalled` (Task 1) does not return it; `structure_next` is unchanged (a cancelled note is not Waiting).
- **Organizer:** it keeps `current: Mutex<Option<MessageId>>` and one `Cancel` for the model. Before a call: lock, `clear()`, set `current`. After: lock, clear `current`. `Worker::cancel(id)` locks and sets the flag only if `current == Some(id)`; otherwise it does nothing. On `StructureOutcome::Cancelled`: if the worker is closing, leave the note Waiting (it is organized the next time the window opens); else `mark_cancelled` and report `Finished` with the card. A cancelled call does not count for `ProviderHealth` and does not start the retry timer.
- **Closing the window:** `close_worker` sets the model's flag and the GitHub reader's flag before waiting; both children die with their groups; `QUIT_WAIT` stays as the upper bound. A reading cut this way records nothing (`last_read` unchanged).
- **The window** (board 08): up to 10 s the line is the plan 3 «Organizando · 3 s», with no button. From `STILL_AFTER` on: «Ainda organizando · 12 s» and the bordered small button «Cancelar» — only on the note the organizer is working on, never on the ones waiting in line. Pressed: «Cancelando…» and the button disabled, same size, until the worker's event arrives. Cancelled: neutral tag «Não organizada», «você cancelou», and the bordered button «Organizar» (`Job::Retry`). Nothing organizes it again by itself: not the 60 s retry, not «Tentar» in a banner, not the next opening. If the model's response landed first, the card arrives as usual and the cancel did nothing. Screen readers hear «Organização cancelada». On the project page's result line (Task 6) the same three states show.
- **CLI:** `messages.rs` gains the reason for `Cancelled`: «a organização foi cancelada na janela»; `ibid retry` accepts it. The CLI never cancels.

Sentences:

| Key | pt-BR | English |
|---|---|---|
| `cancel_organizing` | Cancelar | Cancel |
| `cancelling` | Cancelando… | Cancelling… |
| `you_cancelled` | você cancelou | you cancelled |
| `organize` | Organizar | Organize |
| `heard_cancelled` | Organização cancelada | Organizing cancelled |

- [ ] **Step 1:** `providers` and `github` tests with a fake program in a temp dir that writes its pid to a file and sleeps 30 s: `cancelling_kills_the_process_group` (cancel after 100 ms → the call returns `Cancelled` in under 2 s and `kill -0 <pid>` fails; a grandchild started by the fake is gone too); `a_flag_set_and_cleared_before_the_call_cancels_nothing`; the timeout tests pass unchanged; the `gh` argv tests pass unchanged. Run: fail. Implement.
- [ ] **Step 2:** Core tests: `FakeStructurer` scripted to return `Cancelled` → `StructureOutcome::Cancelled`, the note is Waiting and has no items; `mark_cancelled` on a note already Structured changes nothing; `retryable` true and `stalled` empty for a cancelled note. Store contract: `Unstructured(Cancelled)` round-trips in `MemStore` and `SqliteStore`.
- [ ] **Step 3:** Worker tests: `cancel_during_the_call_writes_nothing_and_marks_cancelled`; `a_response_that_lands_before_the_cancel_wins` (the scripted model returns; `cancel(id)` is called after `Finished` was reported → the note is Structured with its items, the flag is clear for the next note, and that next note is organized normally); `cancel_for_a_note_in_line_does_nothing`; `a_cancelled_note_is_not_retried_by_the_timer_or_at_the_next_start` (advance past `RETRY_EVERY`; reload) and is organized by `Job::Retry`; `closing_during_a_call_leaves_the_note_waiting_and_no_process` (with the sleeping fake as the model: after `close` the pid is gone and the note is Waiting); `a_cancelled_call_does_not_change_the_provider_health`.
- [ ] **Step 4:** Headless tests: `board_08_cancel_appears_after_ten_seconds` (9.9 s no button, 10.1 s the button, on the working note only); `pressing_cancel_shows_cancelling_with_the_button_the_same_size`; `a_cancelled_note_offers_organizar_and_says_who_cancelled`; `the_card_wins_when_it_arrives_while_cancelling`. Scenes `ainda-organizando`, `cancelando`, `cancelada`.
- [ ] **Step 5:** Gates. Commit `feat: cancelar a organização de uma nota; nenhum processo de modelo ou do gh fica para trás`.

**What the owner may change:** «Cancelar» as a button (DESIGN.md has it as a pending question); the 10 s before it shows; a cancelled note organized only on click; «você cancelou» without the time; a note cut by closing the window being organized at the next opening without asking.

### Task 13: carried debts, the walk in both languages, and the documents

**Files:**
- Modify: `crates/ui/src/{compose.rs,main.rs,i18n.rs,boards_test.rs,scenes.rs}`, `crates/ui/src/view/fatal.rs`, `crates/cli/src/messages.rs` and the CLI end-to-end expectations that quote the changed sentences, `AGENTS.md`, `DESIGN.md`, `docs/conferir-na-janela.md`

**Interfaces (produces):**
```rust
// ui compose.rs
OpenError::AlreadyOpen                      // another window holds `<data dir>/ibid.lock`
pub struct Deps { /* … */ pub lock: std::fs::File }   // held for the life of the window; released by the OS when the process ends
```
Rules.
- **One window per notes file.** `compose::open` creates `ibid.lock` beside the database and takes `File::try_lock` (std, no dependency, no `unsafe`); if another process holds it → `OpenError::AlreadyOpen` and the fatal screen says «O ibid já está aberto em outra janela. Feche esta e use a que já está aberta.» / "ibid is already open in another window. Close this one and use the one already open." with the existing «Fechar» action only. The `ibid` command line does not take the lock and keeps working beside the window. Scenes and tests use temp dirs, so they never meet a real lock.
- **No tooling in the shipped program.** `main.rs::check_args`: built without the `scenes` feature, any argument at all is refused with exit code 2 and the existing usage sentence; `--snap` and its companions exist only with the feature.
- **CLI sentences about GitHub in the third person** (`messages.rs`, lines about `gh`, repositories and readings only), same facts and commands: «Não encontrei o programa gh. …» → «O programa gh não está instalado. O ibid usa o gh para ler issues e PRs do GitHub; sem ele, o resto funciona normalmente.»; «Encontrei o gh, mas não consegui rodá-lo. …» → «O gh foi encontrado, mas não pôde ser rodado. Confira a instalação com `gh --version`.»; «O gh está instalado, mas não consegui falar com ele: …» → «O gh está instalado, mas não respondeu: …»; «Liguei {repo} ao projeto «x».» → «{repo} ligado ao projeto «x».»; «Desliguei {repo} do projeto «x». …» → «{repo} desligado do projeto «x». As notas e os itens continuam onde estavam.»; «…, então não criei outro.» → «…, então nenhum outro foi criado.»; «Li 4 issues e 2 PRs de {repo}.» → «4 issues e 2 PRs lidos de {repo}.» (and the two one-sided forms alike: «2 PRs lidos de {repo} (nenhuma issue aberta).»); «não consegui falar com o GitHub. …» → «o GitHub não respondeu. Confira a internet e tente de novo.»; every «Não consegui ler {repo}…» → «{repo} não foi lido…» with the rest of each sentence unchanged; «Não consegui listar os seus repositórios: …» → «Os seus repositórios não foram listados: …». A test in `messages.rs` checks that no sentence built by the GitHub functions contains «consegui», «encontrei», «criei», «liguei» or starts with «Li ».
- **The walk.** `boards_test` gains `every_scene_has_a_board_test_or_is_in_extras` (it compares `SCENES` with the scenes the tests ask for) and the clipping walk runs every scene of this plan at 720×480 and 1280×800, in pt-BR and English, light and dark: no text leaves its box, nothing leaves the window, every focusable element is reached by Tab or by the arrow keys its container declares, and exactly zero or one primary-filled button is on screen. One Tab walk per new screen records its order in the test as plan 3 did.
- **Documents.** `AGENTS.md`: the table "Que mudança vai em qual crate" gains rows for `ui/src/screens/` (state and keys of each screen), `ui/src/nav.rs` (the only place that changes the screen), `ui/src/i18n/` (text per screen), `core` read models (`project_page`, `item_page`, `palette`) and `usecases/{item,settings,upkeep}.rs`; the invariants gain "the window takes `ibid.lock`; the command line does not" and "a cancelled note is organized again only when the person asks". `DESIGN.md`: one log entry per item of "Decisions made in this plan", marked as built from proposals pending the owner's review, and the open questions it closes or leaves. `docs/conferir-na-janela.md`: a section per new screen with what only a real window shows (focus after closing each overlay, the drawer closing on choice, scroll with 300 items, typing speed in the search with a large file, «Cancelar» with a real model — the last one for the controller only).

- [ ] **Step 1:** Tests first: two `compose::open` on the same temp dir → the second is `AlreadyOpen`, and after dropping the first it opens; `check_args` without the feature refuses `--snap` (a `#[cfg(not(feature = "scenes"))]` test) and with it accepts the documented form; the `messages.rs` guard; `every_scene_has_a_board_test_or_is_in_extras`. Run: fail.
- [ ] **Step 2:** Implement; fix what the walk finds in the screens of Tasks 5–12 (each fix named in the report with its scene). Scene `ja-aberto`.
- [ ] **Step 3:** Render every scene of the plan in both themes at 1280×800 and 720×480 into a scratch directory and list in the report, beside each board, what differs from it and which decision of this plan explains it.
- [ ] **Step 4:** Gates. Commit `feat(ui): uma janela por arquivo de notas; frases do GitHub na linha de comando sem primeira pessoa; documentos do plano 4`.

**What the owner may change:** refusing a second window (the alternative is bringing the first to the front, which Rune does not offer today); the new CLI wording.

---

## Self-review

**Spec coverage ("Telas").** Chat — plan 3, plus Tasks 5 (keys), 7 (move), 11 (model menu, first run), 12 (cancel). Projetos (criar, ligar a repositórios, Notas sem projeto) — Tasks 5 and 10; renomear and unir stay in the command line (Out of this plan). Projeto — Tasks 3, 5, 6. Afirmação (texto, origem, autoria, cadeia) — Tasks 3, 4, 8. Busca (texto e entidade, including what no longer holds) — Tasks 3, 9. Ajustes (provider, model, prompts, repositories) — Tasks 4, 11; the per-project prompt is a spec proposal and is out. Primeira abertura — Task 11. Boards: 08 → Task 12; 09 → Tasks 7 and 11; 10 → Tasks 5, 9, 10, 11; 11 → Task 11; `projeto/01-02` → Tasks 5, 6, 10; `item/01` → Tasks 7, 8; `busca/01` → Task 9; `novo-projeto/01` → Task 10; `ajustes/01-02` → Task 11. Drawn and deliberately not built, each with its reason in "Decisions": the test call and its two states, install commands, repository metadata and account name, the purged-origin item state, the GitHub login banner, «Entrar pelo navegador», note and image counts, the time on «você cancelou».

**Type consistency.** `Screen` grows only in Tasks 1, 5, 11; `Dest` in 5, 10, 11; only `nav.rs` assigns `State::screen`. Overlays are `State` fields owned by one module each: `picker` (7), `panel` (8), `palette` (9), `new_project` (10), `model_menu` (11); `nav::escape` closes them in the reverse order of that list, then the plan 3 ones. Every page request carries a `Seq` and its `landed` drops stale replies (`Project`, `Item`, `Found`, `Settings`, `Repos`). `CardLine` is the one row type for cards, sections, the panel and search, built only by `item_lines`. `ItemAction` is produced by core (Task 3) and executed by `Job::ItemAct` (Task 8), except `Move`, which goes through `Picker` (Task 7). `Moved`/`Took` (Task 7) serves the 8 s after a move and after a completion (Task 8). `Cancel` is defined in core (Task 12) and held by both adapters. Lanes: quick (store now, pages, item actions, settings), organizer (the only caller of the model), reader (the only caller of `gh`: readings, repository list, import, link), search (latest query only), and short-lived threads for detection.

**Order and independence.** 1 and 2 change nothing visible and are checked by byte-identical snaps. 3 and 4 are core-only and testable without a window. 5 gives navigation and an empty project page; 6 fills it; 7 works from the chat alone; 8 needs 6 and 7; 9 needs 5 and 8; 10 needs 4 and 5; 11 needs 4 and 5; 12 needs 1 only and may run any time after it; 13 is last.

**Proportion.** Thirteen tasks. The largest are 6, 8 and 11 (a screen with a states sheet each); if one must be split, cut at the files: 6 into sections / GitHub section, 8 into panel / actions, 11 into Ajustes / model menu and first run. Nothing in the plan adds a dependency, a table or a `gh` call; the only new stored things are one kind of relation row already allowed by the schema (completion by hand), one failure word (cancelled) and a lock file.

**Not verified while writing this plan** (the implementer checks against the Rune source at the pinned rev before relying on it, and reports if it differs): the exact Rune calls for trapping focus in a second kind of overlay, for moving focus to a keyed element from `nav::go`, and for asking a wake at a future instant; that `on_key_capture` sees `Ctrl K` and `Ctrl S` before a focused text field does; that `std::fs::File::try_lock` behaves as an advisory lock on the data dir's filesystem.
