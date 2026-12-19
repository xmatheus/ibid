-- Version 3: the colour of each project's icon.

-- INSERT only: each choice is a row; the last one written (highest seq) wins per project resolved
-- through merges. `color` is `ProjectColor::as_str`; an unknown word reads as the default.
CREATE TABLE project_color_log (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id BLOB NOT NULL REFERENCES entities(id),
    color TEXT NOT NULL,
    at TEXT NOT NULL,
    device_id BLOB NOT NULL
);
