-- Version 7: what keeps the reads of a large notes file bounded.

-- The retractions of a few items or relations, without reading every retraction.
CREATE INDEX IF NOT EXISTS retractions_target ON retractions(target_id);

-- Cache: the words of each cached title (`host::title_words`), written and deleted together with
-- its `host_item` row. Declared exception to INSERT-only, like `host_item`.
CREATE TABLE IF NOT EXISTS host_item_word (
    word TEXT NOT NULL,
    repo TEXT NOT NULL COLLATE NOCASE,
    number INTEGER NOT NULL,
    PRIMARY KEY (word, repo, number)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS host_item_word_item ON host_item_word(repo, number);

-- A message's latest state (highest seq) without sorting its rows: `oldest_waiting` asks it of
-- every message.
CREATE INDEX IF NOT EXISTS message_status_latest ON message_status(message_id, seq);
