-- Versão 2: ligações projeto↔repositório e cache de issues e PRs do GitHub.
-- Repositório = "dono/nome", comparado sem caixa (COLLATE NOCASE; os nomes são só ASCII).

-- Só INSERT: ligar e desligar são linhas; vale a última gravada (maior seq) por
-- (projeto resolvido pelas fusões, repositório).
CREATE TABLE project_repo_log (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id BLOB NOT NULL REFERENCES entities(id),
    repo TEXT NOT NULL COLLATE NOCASE,
    linked INTEGER NOT NULL,
    at TEXT NOT NULL,
    device_id BLOB NOT NULL
);

-- Cache: sobrescrito por (repo, number). Exceção declarada ao só INSERT.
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

-- Cache: última leitura com sucesso de cada repositório; vale a última gravação.
CREATE TABLE host_read (
    repo TEXT PRIMARY KEY COLLATE NOCASE,
    at TEXT NOT NULL
);
