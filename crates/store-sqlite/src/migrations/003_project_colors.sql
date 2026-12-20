-- Version 3: the colour of each project's icon.

-- INSERT only: each choice is a row. The rule is `ibid_core::model::colors_in_force`: the
-- survivor's own last row wins; a survivor with no row takes the newest last row among the projects
-- merged into it. `color` is `ProjectColor::as_str`; an unknown word reads as the default.
CREATE TABLE project_color_log (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id BLOB NOT NULL REFERENCES entities(id),
    color TEXT NOT NULL,
    at TEXT NOT NULL,
    device_id BLOB NOT NULL
);
