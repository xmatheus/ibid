# Changelog

What changed for the person using ibid, newest first. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/); while ibid is at 0.x, a new minor version
may change behaviour.

## [Unreleased]

### Changed

- The kind tags (Decision, Task, Question, Fact, Idea) have an icon each, so a list by date
  can be scanned by kind.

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

[Unreleased]: https://github.com/xmatheus/ibid/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/xmatheus/ibid/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/xmatheus/ibid/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/xmatheus/ibid/releases/tag/v0.1.0
