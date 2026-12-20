-- Version 4: renaming a project.

-- INSERT only: each rename is a row on the surviving project; its last row (by seq) is the name in
-- force, else `entities.name`. `name_key` is the lowercased name, as in `entities`. A new project
-- whose name was renamed away by another gets an `entities.name_key` made unique with its id, and
-- its real name as a row here (`rows::insert_entity`).
CREATE TABLE project_name_log (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id BLOB NOT NULL REFERENCES entities(id),
    name TEXT NOT NULL,
    name_key TEXT NOT NULL,
    at TEXT NOT NULL,
    device_id BLOB NOT NULL
);
CREATE INDEX project_name_log_project ON project_name_log(project_id, seq);
