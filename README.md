<p align="center">
  <img src="design/marca/ibid-icone-app.svg" width="96" alt="ibid">
</p>

<h1 align="center">ibid</h1>

<p align="center">
  Project notes that organize themselves.<br>
  Write the way you would in a chat. ibid files each note under the right project
  and shows you when a new note contradicts an old one.
</p>

<p align="center">
  <a href="#why">Why</a> ·
  <a href="#it-uses-the-model-you-already-pay-for">Models</a> ·
  <a href="#github-read-only">GitHub</a> ·
  <a href="#install">Install</a> ·
  <a href="#the-basics">Basics</a> ·
  <a href="#development">Development</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

<p align="center">
  <img src="docs/img/chat.png" width="860" alt="The chat: notes on the left of each card, what ibid made of them inside it">
</p>

## Why

Notes kept in a chat get lost. Nobody knows which decision is still valid, a task
written on Monday is contradicted on Thursday, and the two messages never meet.

ibid keeps the chat and adds the part that was missing:

- **You write, it organizes.** Each note becomes items: decisions, tasks, open
  questions, facts and ideas, each in its project, with its date and the people tagged.
- **Notes that cancel each other are shown.** When a note replaces an older decision,
  the card shows the old line struck out and the new one beside it.
- **It asks only when it must.** If a note could mean two things, ibid asks one
  question, with the answers as buttons.
- **Nothing is lost.** Your message is saved before anything else. Every change is a
  new row, so everything can be undone, and what you delete waits in «Deleted» until
  you remove it for good.
- **Offline first.** Notes live in one SQLite file on your machine. No account, no server.

<p align="center">
  <img src="docs/img/project.png" width="860" alt="A project page: its items by kind, and the open issues and pull requests of its repositories">
</p>

## It uses the model you already pay for

ibid does not ship a model and does not ask for an API key. It calls a command-line
assistant you already have installed and signed in to, with its tools turned off:

| Provider | Program |
|---|---|
| Claude Code | `claude` |
| OpenCode | `opencode` |
| Cursor | `cursor-agent` |
| Antigravity | `agy` |

OpenCode and Antigravity run without any tool; Cursor has no such switch, so ibid runs it in
read-only mode with every permission denied. None of them loads your hooks, plugins or MCP
servers when ibid calls it. OpenCode keeps the calls in its own history, as archived sessions.

You choose the provider and the model in Settings. Without one, notes are still saved
and wait as «Not organized».

## GitHub, read-only

A project can be linked to GitHub repositories. ibid then shows their open issues and
pull requests on the project page, lets you mention them in a note (`#44`,
`owner/repo#41`), and warns when an item points at something already closed.

ibid **only reads** GitHub, through the [`gh`](https://cli.github.com) program you
are signed in to. It never creates, edits or comments on anything.

## Install

Linux (x86_64) only for now. This puts `ibid-ui` (the window) and `ibid` (the same notes
from the terminal) in `~/.local/bin`:

```sh
curl -L https://github.com/xmatheus/ibid/releases/latest/download/ibid-x86_64-linux.tar.gz \
  | tar xz --strip-components=1 -C ~/.local/bin --wildcards '*/ibid' '*/ibid-ui'
```

Then run `ibid-ui`. To update, run the same command again; to remove, delete the two files.
Every version, with its checksum, is on the
[releases page](https://github.com/xmatheus/ibid/releases).

### From source

You need [rustup](https://rustup.rs); the toolchain version is pinned in
`rust-toolchain.toml`.

```sh
git clone https://github.com/xmatheus/ibid
cd ibid
cargo build --release
./target/release/ibid-ui
```

## The basics

| | |
|---|---|
| `#name` | tag a project, an issue or a pull request |
| `@name` | tag a person |
| `Ctrl K` | search, or go to a project |
| `Ctrl B` | hide or show the sidebar |
| `Ctrl Z` | undo the last thing you did |
| `F2` | rename the open project |

From the terminal:

```sh
ibid note "mudamos pra sqlite, o @João revê a migração até sexta #notas"
ibid show notas
ibid search migração
ibid log
ibid read 94cdf612   # a whole note: its text, its image files and its items
```

Notes are stored in `~/.local/share/ibid/ibid.db`; set `IBID_DB` to use another file.
The window is in Portuguese and English and follows the system language.

## Status

ibid is at version 0.x: it works, and details still change between
versions. See the [changelog](CHANGELOG.md).

## Development

The rules of the codebase, its layout and the checks every change must pass are in
[AGENTS.md](AGENTS.md). In short:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p ibid-ui --features scenes --all-targets -- -D warnings
cargo test --workspace
```

The window is built with [Rune](https://github.com/anomalyco/rune). The design guide
and every screen's board are under [`design/`](design/), and the product brief is in
[DESIGN.md](DESIGN.md) (in Portuguese).

## License

[MIT](LICENSE). The bundled Atkinson Hyperlegible fonts are under the
[SIL Open Font License](crates/ui/assets/fonts/OFL.txt).
