# Changelog

What changed for the person using ibid, newest first. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/); while ibid is at 0.x, a new minor version
may change behaviour.

## [Unreleased]

## [0.3.0] - 2026-12-22

**Before updating:** this version changes the format of the notes file the first time it opens
it, and 0.2.0 cannot open the file afterwards. To be able to go back, close ibid and copy its
data folder (`~/.local/share/ibid`) first.

### Added

- A task on a project's page has a box that completes it, and Space does the same on the
  chosen row; "Undo" stays for 8 s.
- "1 question waiting" in the sidebar, under Chat, leads to the oldest question ibid asked you
  and still has no answer.
- A question can be answered on the project's page, under the item that waits on it.
- "To do" in the sidebar: the open tasks of every project in one page, by due date, with the
  open questions after them. Tasks are completed and questions answered there; the number in
  the sidebar counts what is overdue or due today.
- With several accounts signed in to `gh`, "New project" and "Link repositories" let you choose
  the account whose repositories are listed. Each repository is read with the account it was
  linked with, whichever is active in `gh`.
- OpenCode, Cursor and Antigravity can organize the notes, each with its tools off. Their models
  come from your account, with a filter for long lists; "Automatic" leaves the choice to the
  program.
- An item that cites an image (`[imagem 1]`) shows its thumbnail on the project's page, in "To do"
  and in the item's panel; a click opens the whole image.

### Changed

- The kind tags (Decision, Task, Question, Fact, Idea) have an icon each, so a list by date
  can be scanned by kind. The icons are also on the chat's cards and in the search.
- A task past its date says "overdue since Dec 10", in the warning colour on the project's page;
  today and tomorrow are named.
- The last organized note offers "Undo" (`Ctrl Z`) instead of "Delete items". Older notes no
  longer show the button: delete them from their "⋯" menu.
- "Move to project" on a card shows with the pointer or the focus on the item.
- A project with more than one repository shows "2 repositories", which lists them.
- By date, what an item replaces or waits on starts under its text, and the day is said once.
- When GitHub cannot be read, the sidebar says it in short, with "Try again" and "See details",
  which opens Settings › GitHub.
- On the first start without Claude Code, ibid uses another installed program instead of asking
  you to install it.

## [0.2.0] - 2026-12-21

### Added

- An image pasted, dropped or attached leaves `[imagem N]` where you are writing, and its
  thumbnail shows the same number; removing it takes the marker out and renumbers the rest.
- Settings › Appearance has a theme: System, Light or Dark.
- `ibid read <code>` shows a whole note: its text, the file of each image and its items,
  so another program (an AI assistant, say) can use the notes as reference.

### Changed

- On a project page, an item that replaces another says «replaces the decision from today» and
  shows the old text struck out below it, instead of quoting it with an absolute date.

## [0.1.1] - 2026-12-20

### Added

- A scroll bar on the chat that stands for the whole history: month marks when the pointer
  is over it, and dragging shows the day and its number of notes before jumping there.
- A thin scroll bar on the project page, «Deleted», Settings and the search list.

### Fixed

- Opening a project with thousands of items froze the window. The page now shows at once
  with loading rows, reads only the rows it shows, and lists issues and PRs a page at a time.
- The sidebar no longer recounts every project after each organized note.

## [0.1.0] - 2026-12-20

The first release.

### Added

- The chat: write a note, attach images, tag projects with `#` and people with `@`.
- Notes are organized into decisions, tasks, open questions, facts and ideas by the
  model of a command-line assistant you already use: Claude Code, OpenCode or Cursor.
- A card under each note shows what was made of it, with the replaced line struck out
  when a note changes an earlier decision.
- A question with answer buttons when a note is ambiguous.
- Projects: created by hand or from GitHub repositories you choose; a page per project
  with its items by kind or by date, an icon colour of your choice, rename and delete.
- GitHub, read-only, through `gh`: open issues and pull requests on the project page,
  mentions in notes, and a warning when an item points at something already closed.
- The item panel, beside the list or as a page: its history, where it came from, edit,
  move to another project, complete, delete.
- «Deleted»: what you delete waits there and can be restored or removed for good.
- Undo and redo for everything, with `Ctrl Z` and `Ctrl Shift Z`.
- Search with `Ctrl K`.
- Settings inside the app: provider, model, guidance for the model, GitHub, where an
  item opens.
- A collapsible sidebar and a content column you can resize.
- Light and dark themes; Portuguese and English.
- `ibid`, the command-line program, over the same notes file.

[Unreleased]: https://github.com/xmatheus/ibid/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/xmatheus/ibid/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/xmatheus/ibid/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/xmatheus/ibid/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/xmatheus/ibid/releases/tag/v0.1.0
