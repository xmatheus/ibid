-- Version 1. Ids: 16-byte BLOB. Instants: TEXT, RFC 3339 UTC with nanoseconds (sorts as text).
-- INSERT only; DELETE only in purge_message. Every row stores device_id.

CREATE TABLE device (
    id BLOB PRIMARY KEY
);

CREATE TABLE messages (
    id BLOB PRIMARY KEY,
    device_id BLOB NOT NULL,
    text TEXT NOT NULL,
    sent_at TEXT NOT NULL
);
CREATE INDEX messages_sent_at ON messages(sent_at);

-- The latest by `at` wins; on a tie, the highest seq. No row = Waiting.
CREATE TABLE message_status (
    seq INTEGER PRIMARY KEY,
    message_id BLOB NOT NULL REFERENCES messages(id),
    device_id BLOB NOT NULL,
    state TEXT NOT NULL,
    at TEXT NOT NULL
);
CREATE INDEX message_status_message ON message_status(message_id, at);

-- The content lives on disk, in <db>.files/<sha256>.
CREATE TABLE attachments (
    sha256 TEXT PRIMARY KEY,
    device_id BLOB NOT NULL
);

CREATE TABLE message_attachments (
    message_id BLOB NOT NULL REFERENCES messages(id),
    position INTEGER NOT NULL,
    sha256 TEXT NOT NULL REFERENCES attachments(sha256),
    mime TEXT NOT NULL,
    device_id BLOB NOT NULL,
    PRIMARY KEY (message_id, position)
);
CREATE INDEX message_attachments_sha256 ON message_attachments(sha256);

-- name_key = lowercased name (Unicode), for case-insensitive uniqueness.
CREATE TABLE entities (
    id BLOB PRIMARY KEY,
    device_id BLOB NOT NULL,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    name_key TEXT NOT NULL,
    UNIQUE (kind, name_key)
);

-- The latest merge (highest seq) of each from_id wins.
CREATE TABLE entity_merges (
    seq INTEGER PRIMARY KEY,
    from_id BLOB NOT NULL REFERENCES entities(id),
    into_id BLOB NOT NULL REFERENCES entities(id),
    device_id BLOB NOT NULL,
    at TEXT NOT NULL
);

-- null author_* = the user.
CREATE TABLE claims (
    id BLOB PRIMARY KEY,
    device_id BLOB NOT NULL,
    message_id BLOB NOT NULL REFERENCES messages(id),
    kind TEXT NOT NULL,
    text TEXT NOT NULL,
    created_at TEXT NOT NULL,
    due TEXT,
    author_provider TEXT,
    author_model TEXT,
    pending_on BLOB,
    search_rowid INTEGER NOT NULL UNIQUE
);
CREATE INDEX claims_message ON claims(message_id);

CREATE TABLE claim_entities (
    claim_id BLOB NOT NULL REFERENCES claims(id),
    position INTEGER NOT NULL,
    entity_id BLOB NOT NULL REFERENCES entities(id),
    device_id BLOB NOT NULL,
    PRIMARY KEY (claim_id, position)
);
CREATE INDEX claim_entities_entity ON claim_entities(entity_id);

CREATE TABLE relations (
    id BLOB PRIMARY KEY,
    device_id BLOB NOT NULL,
    kind TEXT NOT NULL,
    from_claim BLOB NOT NULL REFERENCES claims(id),
    to_claim BLOB NOT NULL REFERENCES claims(id),
    message_id BLOB NOT NULL REFERENCES messages(id),
    created_at TEXT NOT NULL
);
CREATE INDEX relations_to ON relations(to_claim);
CREATE INDEX relations_from ON relations(from_claim);
CREATE INDEX relations_message ON relations(message_id);

-- Polymorphic target ('claim' | 'relation' | 'retraction'): no foreign key, checked in code.
CREATE TABLE retractions (
    id BLOB PRIMARY KEY,
    device_id BLOB NOT NULL,
    target_kind TEXT NOT NULL,
    target_id BLOB NOT NULL,
    at TEXT NOT NULL,
    author_provider TEXT,
    author_model TEXT
);

CREATE TABLE questions (
    id BLOB PRIMARY KEY,
    device_id BLOB NOT NULL,
    message_id BLOB NOT NULL REFERENCES messages(id),
    text TEXT NOT NULL,
    options_json TEXT NOT NULL
);
CREATE INDEX questions_message ON questions(message_id);

-- One per question; null answer = dismissed.
CREATE TABLE question_resolutions (
    question_id BLOB PRIMARY KEY REFERENCES questions(id),
    device_id BLOB NOT NULL,
    answer TEXT,
    at TEXT NOT NULL
);

-- Question already completed by a batch with `answers`; at most once.
CREATE TABLE question_followups (
    question_id BLOB PRIMARY KEY REFERENCES questions(id),
    device_id BLOB NOT NULL
);

-- The latest by `at` wins; on a tie, the highest seq.
CREATE TABLE settings (
    seq INTEGER PRIMARY KEY,
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    device_id BLOB NOT NULL,
    at TEXT NOT NULL
);
CREATE INDEX settings_key ON settings(key, at);

-- Only the fact, no content.
CREATE TABLE purges (
    id INTEGER PRIMARY KEY,
    device_id BLOB NOT NULL,
    at TEXT NOT NULL
);

-- Only the text of the items; rowid = claims.search_rowid. `secure-delete`: deleting removes the
-- terms from the index for good, leaving no tombstones (FTS5 >= 3.42).
CREATE VIRTUAL TABLE search USING fts5(
    text,
    tokenize = "unicode61 remove_diacritics 2"
);
INSERT INTO search (search, rank) VALUES ('secure-delete', 1);
