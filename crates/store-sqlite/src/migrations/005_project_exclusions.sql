-- Version 5: excluding a project («Excluir projeto»), and restoring it.

-- INSERT only: each exclusion or restoration is a row on the surviving project; its last row (by
-- seq) wins. The project's items are retracted by retractions written in the same transaction, at
-- the same instant `at` (`ibid_core::usecases::delete_project`).
CREATE TABLE project_exclusion_log (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id BLOB NOT NULL REFERENCES entities(id),
    excluded INTEGER NOT NULL,
    at TEXT NOT NULL,
    device_id BLOB NOT NULL
);
