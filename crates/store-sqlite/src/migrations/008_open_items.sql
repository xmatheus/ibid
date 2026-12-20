-- Version 8: a project page reads the first open issues and PRs of a repository, newest first,
-- from this index in their order instead of sorting every cached item of the repository.
CREATE INDEX IF NOT EXISTS host_item_open ON host_item(repo, state, updated_at, number);
