-- Version 9: which `gh` account reads each repository, on a machine with several.

-- INSERT only: each choice is a row and a repository's last row wins. `login` NULL (or no row) is
-- the account active in `gh`. Only the login: a token is never stored.
CREATE TABLE repo_account_log (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    repo TEXT NOT NULL,
    login TEXT,
    at TEXT NOT NULL,
    device_id BLOB NOT NULL
);
CREATE INDEX repo_account_log_repo ON repo_account_log(repo, seq);
