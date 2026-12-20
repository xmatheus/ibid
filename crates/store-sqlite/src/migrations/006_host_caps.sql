-- Version 6: repositories whose first read stopped at the cap (the 300 most recently updated open
-- items), with how many GitHub says are open (NULL: that count could not be read).

-- Cache: overwritten per repository, and the row deleted when a read is no longer capped.
-- Declared exception to INSERT-only, like `host_item` and `host_read`.
CREATE TABLE host_cap (
    repo TEXT PRIMARY KEY COLLATE NOCASE,
    open INTEGER
);
