-- Version 2: project↔repository links and the cache of GitHub issues and PRs.
-- Repository = "owner/name", compared case-insensitively (COLLATE NOCASE; names are ASCII only).

-- INSERT only: linking and unlinking are rows; the last one written (highest seq) wins per
-- (project resolved through merges, repository).
CREATE TABLE project_repo_log (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id BLOB NOT NULL REFERENCES entities(id),
    repo TEXT NOT NULL COLLATE NOCASE,
    linked INTEGER NOT NULL,
    at TEXT NOT NULL,
    device_id BLOB NOT NULL
);

-- Cache: overwritten per (repo, number). Declared exception to INSERT-only.
CREATE TABLE host_item (
    repo TEXT NOT NULL COLLATE NOCASE,
    number INTEGER NOT NULL,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    state TEXT NOT NULL,
    url TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    closed_at TEXT,
    PRIMARY KEY (repo, number)
);

-- Cache: last successful read of each repository; the last write wins.
CREATE TABLE host_read (
    repo TEXT PRIMARY KEY COLLATE NOCASE,
    at TEXT NOT NULL
);
