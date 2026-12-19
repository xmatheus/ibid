# ibid · GitHub (só leitura) · Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Do terminal, ligar um projeto a repositórios do GitHub, ler as issues e os PRs deles pelo `gh`, citá-los numa nota como entidades, vê-los na visão do projeto e receber o aviso "possivelmente vencido" quando uma issue citada fecha ou um PR citado entra.

**Architecture:** Mais uma porta e um adaptador no mesmo desenho do plano 1. `ibid-core` ganha os tipos de repositório/issue/PR, a porta `CodeHost` (ler do GitHub), a porta `Repos` (guardar ligações projeto↔repositório e o cache de issues e PRs) e os casos de uso. `ibid-store-sqlite` implementa `Repos` no mesmo arquivo, com a primeira migração de esquema (v1→v2). O crate novo `ibid-github` implementa `CodeHost` chamando o `gh`. O `ibid` (cli) liga tudo.

**Tech Stack:** o do plano 1 (Rust 1.99.1 edição 2024, `rusqlite` bundled, `serde_json`, `chrono`, `thiserror`, `pollster`). Nenhuma dependência nova: o `gh` é chamado por `std::process`, como o `claude` em `crates/providers/src/cli.rs`.

**Spec:** `docs/superpowers/specs/2026-12-18-notas-design.md`, seções "Entidades" e "GitHub". Regras do repositório: `AGENTS.md`.

**Este é o plano 2 de 4.** Fica fora dele, por decisão registrada: o **login pelo navegador** (segundo adaptador de `CodeHost`, falando direto com a API). Ele exige um app registrado no GitHub pelo dono do projeto e um cofre de senhas; entra num plano próprio quando o identificador do app existir. Sem `gh`, o ibid segue funcionando sem GitHub, como o spec prevê.

## Global Constraints

- **O ibid só lê o GitHub.** O adaptador chama apenas: `gh --version`, `gh auth status`, e `gh api` em GET. Nos argumentos de `gh api` nunca aparecem `-X`, `--method`, `-f`, `-F`, `--field`, `--raw-field` nem `--input` (com `-f`/`-F` o `gh` troca para POST): parâmetros vão na URL. Nunca `gh auth token`. Um teste confere o argv exato de cada chamada.
- **Texto para a pessoa:** para o GitHub usa-se "ler" ("Li 12 issues e 3 PRs de acme/site"), nunca "atualizar", "sincronizar" ou "enviar". Frases simples, em português, dizendo o que aconteceu e o que a pessoa pode fazer. Palavras do produto: "item", "organizar", "Notas sem projeto". Erros no stderr com saída ≠ 0.
- **Nenhum agente nem teste chama o `gh` de verdade na rede** (usaria a conta do dono do projeto). Testes usam um `gh` falso (script num diretório temporário posto no PATH) e respostas escritas à mão no formato documentado da API REST do GitHub, em `crates/github/tests/fixtures/`. `gh --help` e `gh api --help` podem ser lidos. Nunca chamar modelo de verdade; nunca rodar o binário sem `IBID_DB`.
- `cargo` fica em `~/.cargo/bin/cargo`. Portões ao fim de toda task: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- `ibid-core` sem I/O e sem depender de outro crate do workspace; adaptadores dependem só de `ibid-core`; só `cli` conhece todos.
- Tabelas de mensagens, itens, entidades, relações e retratações continuam só com `INSERT`. As ligações projeto↔repositório também são um registro só de inserção (ligar e desligar são linhas; vale a última). **O cache de issues e PRs é a exceção declarada no spec: pode ser sobrescrito.**
- Uma issue ou PR, como entidade, tem o nome `dono/repo#número` (ex.: `acme/site#12`) e o tipo `Issue` ou `PullRequest`. Título e estado ficam só no cache.
- O modelo continua sem criar projetos. Só pode citar issues e PRs da lista que recebe; uma citação fora da lista é descartada sem falhar a nota.
- Nenhum texto de interface no core: erros são enums.
- Dados de teste em português com acentos; repositórios de exemplo `acme/site` e `acme/api-de-notas`.
- Commits ao fim de cada task, mensagens em português como o histórico, sem linhas de atribuição, sem push.

## Review Focus

1. **Sem `gh`, ou com `gh` sem login.** Notas, busca e projetos funcionam igual; os comandos de GitHub dizem o que falta e como resolver. Teste na Task 6 (`without_gh_everything_else_works`).
2. **Um repositório ligado some, muda de nome ou perde o acesso (404/403).** A leitura dos outros continua, o cache daquele fica como estava, e o relatório nomeia o repositório. Teste na Task 4 (`a_failing_repo_does_not_stop_the_others`).
3. **Mais de 100 itens.** Repositório com 250 issues abertas e conta com 130 repositórios: todas as páginas são lidas. Teste na Task 3 (`reads_every_page`).
4. **A issue já estava fechada quando o item foi escrito.** Sem aviso. Fechou depois: aviso. Reabriu: o aviso some. Teste na Task 4 (`stale_only_when_closed_after_the_item`).
5. **O modelo cita o que não recebeu, ou erra o tipo** (chama um PR de issue). A citação desconhecida é descartada, o tipo vem do cache, a nota é organizada. Teste na Task 5 (`unknown_issue_is_dropped_and_kind_comes_from_the_cache`).

---

## Estrutura de arquivos

```
crates/core/src/
  host.rs                          RepoRef, ItemRef, HostItem, HostItemKind, HostState, stale (pura), pick_host_items (pura)
  ports.rs                         + CodeHost, HostError, Repos
  testing/repos_contract.rs        contrato da porta Repos
  testing/mem_store.rs             + impl Repos for MemStore
  testing/fakes.rs                 + FakeHost
  usecases/repos.rs                link_repo, unlink_repo, import_repo, linked_repos, read_host
  usecases/structure.rs            issues e PRs conhecidos no prompt; tags com #12 e dono/repo#12
  response.rs, prompt.rs, usecases/batch.rs   issues e PRs voltam a ser entidades
  project_view.rs                  + itens do GitHub e aviso de vencido
crates/store-sqlite/src/
  migrations/002_github.sql        tabelas project_repo_log e host_item
  repos.rs                         impl Repos for SqliteStore
  lib.rs                           migração v1→v2
crates/github/                     crate novo `ibid-github`
  src/lib.rs                       GhHost: impl CodeHost
  src/run.rs                       chamar o gh com prazo
  src/parse.rs                     JSON da API → RepoRef / HostItem
  tests/fixtures/*.json
crates/cli/src/main.rs, messages.rs   comandos `ibid github …`, `show` com issues e PRs
AGENTS.md                          porta Repos, crate github existente, regra "só lê"
```

---

### Task 1: Tipos do GitHub, portas `CodeHost` e `Repos`, contrato e dublês

**Files:**
- Create: `crates/core/src/host.rs`, `crates/core/src/testing/repos_contract.rs`
- Modify: `crates/core/src/lib.rs`, `crates/core/src/ports.rs`, `crates/core/src/testing/{mod.rs,mem_store.rs,fakes.rs}`, `crates/core/src/usecases/tests/mod.rs` (o `SpyStore` delega `Repos`)

**Interfaces:**
- Consumes: `EntityId`, `EntityKind`, `Claim`, `StoreError`, `Clock` do plano 1.
- Produces (em `host.rs`, reexportado pelo `lib.rs`):

```rust
/// "dono/nome", validado: duas partes não vazias de letras ASCII, dígitos, `-`, `_`, `.`; sem espaços.
pub struct RepoRef(String);            // Display = "acme/site"; FromStr com erro HostRefError
impl RepoRef { pub fn owner(&self) -> &str; pub fn name(&self) -> &str; }

/// "dono/nome#12". Display e FromStr; número > 0.
pub struct ItemRef { pub repo: RepoRef, pub number: u64 }

pub enum HostItemKind { Issue, PullRequest }      // entity_kind() -> EntityKind
pub enum HostState { Open, Closed, Merged }       // Merged só para PullRequest

pub struct HostItem {
    pub at: ItemRef,
    pub kind: HostItemKind,
    pub title: String,
    pub state: HostState,
    pub url: String,
    pub updated_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,          // Some quando state != Open
}

/// Aviso "possivelmente vencido": o item do GitHub não está aberto e fechou depois de `claim_created`
/// (ou não se sabe quando fechou).
pub fn stale(item: &HostItem, claim_created: DateTime<Utc>) -> bool;
```

- Produces (em `ports.rs`):

```rust
pub enum HostError { Unavailable, NotFound, Timeout, Failed(String) }   // Unavailable = sem gh ou sem login

pub trait CodeHost {
    /// Repositórios a que a conta tem acesso (dela e das organizações), por atividade recente.
    async fn repos(&self) -> Result<Vec<RepoRef>, HostError>;
    /// Issues e PRs abertos do repositório. NotFound se o repositório não existe ou não é visível.
    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError>;
    /// Um item, aberto ou não.
    async fn item(&self, at: &ItemRef) -> Result<HostItem, HostError>;
}

pub trait Repos {
    /// Registro só de inserção; vale a última linha por (projeto, repositório). NotFound se o
    /// projeto não existe ou não é do tipo Project. Ligar o já ligado (ou desligar o não ligado) é Ok e não grava.
    async fn set_repo_link(&self, project: EntityId, repo: &RepoRef, linked: bool, at: DateTime<Utc>) -> Result<(), StoreError>;
    /// Repositórios ligados ao projeto (seguindo fusões de projeto), em ordem de ligação.
    async fn repos_of_project(&self, project: EntityId) -> Result<Vec<RepoRef>, StoreError>;
    /// Todos os repositórios ligados a algum projeto, sem repetição.
    async fn linked_repos(&self) -> Result<Vec<RepoRef>, StoreError>;
    /// Cache: grava ou sobrescreve por (repo, número). Uma transação.
    async fn put_host_items(&self, items: &[HostItem], fetched_at: DateTime<Utc>) -> Result<(), StoreError>;
    /// Itens do repositório no cache, do atualizado por último para o primeiro.
    async fn host_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, StoreError>;
    async fn host_item(&self, at: &ItemRef) -> Result<Option<HostItem>, StoreError>;
    /// Quando o repositório foi lido pela última vez com sucesso; None = nunca.
    async fn last_read(&self, repo: &RepoRef) -> Result<Option<DateTime<Utc>>, StoreError>;
    async fn set_last_read(&self, repo: &RepoRef, at: DateTime<Utc>) -> Result<(), StoreError>;
}
```

- `testing::FakeHost`: construído com repositórios, itens por repositório e erros por repositório; registra as chamadas (`calls() -> Vec<String>`).
- `testing::repos_contract::run<R: Repos + Store>(make: impl Fn() -> R)`: o contrato, no estilo de `store_contract`.

- [ ] **Step 1: testes de `host.rs`** (falham: módulo não existe)
  - `repo_ref_accepts_owner_and_name`: `"acme/site"`, `"Acme-Org/api_de.notas"` valem; `""`, `"acme"`, `"acme/"`, `"/site"`, `"a/b/c"`, `"acme/si te"`, `"acme/site#1"` não.
  - `item_ref_round_trips`: `"acme/site#12"` ↔ `ItemRef`; `"acme/site#0"`, `"acme/site#x"`, `"#12"` não valem.
  - `stale_only_when_closed_after_the_item`: aberto → false; fechado às 15h com item das 14h → true; fechado às 13h com item das 14h → false; `Merged` igual a fechado; `closed_at: None` com estado fechado → true.
- [ ] **Step 2: implementar `host.rs`** e reexportar.
- [ ] **Step 3: escrever `repos_contract.rs`** com os casos:
  - `link_then_list`: liga `acme/site` e `acme/api-de-notas` ao projeto; `repos_of_project` devolve os dois em ordem; `linked_repos` sem repetição quando dois projetos ligam o mesmo.
  - `unlink_wins_when_written_last` e `relink_after_unlink`.
  - `link_is_idempotent`: ligar duas vezes não duplica.
  - `link_to_unknown_or_non_project_is_not_found`.
  - `links_follow_project_merges`: projeto A fundido em B → `repos_of_project(B)` inclui os de A.
  - `cache_overwrites_by_repo_and_number`: gravar o mesmo `acme/site#12` com título e estado novos substitui; `host_items` ordena por `updated_at` decrescente; título com acento, emoji e quebra de linha volta igual.
  - `host_item_is_none_when_absent`; `last_read_round_trips`.
- [ ] **Step 4: `impl Repos for MemStore`** e rodar o contrato nele (`cargo test -p ibid-core --features testing repos_contract`). Esperado: passa.
- [ ] **Step 5: `CodeHost`, `HostError`, `FakeHost`**; `SpyStore` delega `Repos`.
- [ ] **Step 6: portões e commit** (`feat(core): tipos do GitHub, portas CodeHost e Repos com contrato`).

---

### Task 2: `Repos` no SQLite e a migração v1→v2

**Files:**
- Create: `crates/store-sqlite/src/migrations/002_github.sql`, `crates/store-sqlite/src/repos.rs`
- Modify: `crates/store-sqlite/src/lib.rs`, `crates/store-sqlite/tests/contract.rs`

**Interfaces:**
- Consumes: `Repos`, `repos_contract::run`, tipos de `host.rs` (Task 1).
- Produces: `impl Repos for SqliteStore`; `SCHEMA_VERSION = 2`.

Tabelas (nomes fixos):

```sql
CREATE TABLE project_repo_log (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  project_id TEXT NOT NULL REFERENCES entities(id),
  repo TEXT NOT NULL,            -- "dono/nome", comparado sem caixa
  linked INTEGER NOT NULL,       -- 1 ligou, 0 desligou
  at TEXT NOT NULL,
  device_id TEXT NOT NULL
);
CREATE TABLE host_item (         -- cache: pode ser sobrescrito
  repo TEXT NOT NULL, number INTEGER NOT NULL, kind TEXT NOT NULL, title TEXT NOT NULL,
  state TEXT NOT NULL, url TEXT NOT NULL, updated_at TEXT NOT NULL, closed_at TEXT,
  fetched_at TEXT NOT NULL,
  PRIMARY KEY (repo, number)
);
CREATE TABLE host_read (repo TEXT PRIMARY KEY, at TEXT NOT NULL);   -- cache
```

- [ ] **Step 1: testes que falham** em `tests/contract.rs`:
  - `repos_contract_on_sqlite` (em memória e em arquivo): chama `repos_contract::run`.
  - `a_v1_database_is_migrated_and_keeps_its_data`: cria um banco v1 (executando só o `schema.sql` atual e gravando `user_version = 1`, uma mensagem e um projeto, por uma conexão `rusqlite` do próprio teste), abre com `SqliteStore::open`, confere `user_version = 2`, a mensagem e o projeto ainda lá, e que `set_repo_link` funciona.
  - `a_v3_database_is_refused`: `StoreError::NewerVersion { found: 3, supported: 2 }`, arquivo intocado (mesmo sha256).
  - `two_opens_at_once_migrate_once`: 8 threads abrindo o mesmo arquivo v1; todas abrem; uma só migração (nenhum erro "table already exists").
- [ ] **Step 2: migração em `setup`**: dentro da transação IMMEDIATE que já existe, `0 →` cria o esquema v1 e aplica 002; `1 →` aplica 002; `2 →` nada; maior → `NewerVersion`. `user_version` gravado na mesma transação.
- [ ] **Step 3: `repos.rs`** com as consultas; `repo` comparado com `COLLATE NOCASE`; fusões de projeto resolvidas como `claims_of_entity` já faz (reusar `merges.rs`). `put_host_items` usa `INSERT … ON CONFLICT(repo, number) DO UPDATE`.
- [ ] **Step 4: rodar** `cargo test -p ibid-store-sqlite` 10 vezes seguidas. Esperado: 0 falhas.
- [ ] **Step 5: conferir o invariante**: `grep -n "UPDATE\|DELETE" crates/store-sqlite/src` só mostra o apagar definitivo e as duas tabelas de cache deste plano (`host_item`, `host_read`); `project_repo_log` só recebe INSERT.
- [ ] **Step 6: portões e commit** (`feat(store): ligações de repositório e cache de issues e PRs, migração v2`).

---

### Task 3: crate `ibid-github`, o adaptador `gh`

**Files:**
- Create: `crates/github/Cargo.toml`, `crates/github/src/{lib.rs,run.rs,parse.rs}`, `crates/github/tests/fixtures/{repos-page1.json,issues-open.json,issue-closed.json,pr-merged.json,not-found.json}`, `crates/github/src/tests.rs`
- Modify: `Cargo.toml` (membro do workspace)

**Interfaces:**
- Consumes: `CodeHost`, `HostError`, `RepoRef`, `ItemRef`, `HostItem` (Task 1).
- Produces:

```rust
pub struct GhHost { /* caminho do gh, prazo */ }
impl GhHost {
    /// Procura `gh` nos diretórios dados (o chamador passa o PATH). None se não há.
    pub fn find_in(dirs: &[PathBuf]) -> Option<Self>;
    pub fn with_timeout(self, t: Duration) -> Self;      // padrão 30 s por chamada
    /// `gh auth status`: Ok(true) logado, Ok(false) sem login.
    pub fn logged_in(&self) -> Result<bool, HostError>;
}
impl CodeHost for GhHost { … }
```

Chamadas exatas (o teste de argv confere cada uma, palavra por palavra):

| Operação | argv |
|---|---|
| `logged_in` | `gh auth status` |
| `repos` | `gh api --paginate user/repos?per_page=100&sort=pushed` |
| `open_items` | `gh api --paginate repos/{dono}/{nome}/issues?state=open&per_page=100` |
| `item` | `gh api repos/{dono}/{nome}/issues/{número}` |

O endpoint `issues` devolve issues e PRs: um elemento com o campo `pull_request` é um PR, e `pull_request.merged_at` não nulo com `state: "closed"` é `Merged`. Antes de escrever, o implementador lê `gh api --help` para confirmar como `--paginate` entrega várias páginas (vários arrays JSON em sequência na saída) e escreve o leitor para isso; se a ajuda contradisser a tabela acima, vale a ajuda e o relatório diz o que mudou.

- [ ] **Step 1: testes de `parse.rs`** (falham): `parses_issue_and_pr_from_the_issues_endpoint` (um de cada, títulos "Migração do banco não é só cópia" e "feat: ação de exportar 🚀"), `closed_pr_with_merged_at_is_merged`, `closed_pr_without_merged_at_is_closed`, `reads_several_json_arrays_in_a_row` (saída de `--paginate`), `unknown_fields_are_ignored`, `garbage_is_failed_not_a_panic` (HTML, vazio, JSON de erro `{"message":"Not Found"}`).
- [ ] **Step 2: implementar `parse.rs`** com `serde`.
- [ ] **Step 3: testes com um `gh` falso** (script `sh` num diretório temporário, que grava o argv num arquivo e imprime uma fixture):
  - `argv_is_exactly_the_read_only_call` para as quatro operações; e `no_call_ever_carries_a_write_flag`: nenhum argv contém `-X`, `--method`, `-f`, `-F`, `--field`, `--raw-field`, `--input`.
  - `reads_every_page`: 250 issues em três arrays → 250 itens; 130 repositórios em duas páginas → 130.
  - `not_found_and_no_access_are_not_found`: saída 1 com `HTTP 404` (e com `HTTP 403`) no stderr → `HostError::NotFound`.
  - `not_logged_in_is_unavailable`: `gh auth status` com saída 1 → `logged_in() == Ok(false)`; `gh api` com "gh auth login" no stderr → `Unavailable`.
  - `a_slow_gh_times_out_and_is_killed`: script que dorme; prazo de 300 ms → `Timeout`, e o processo não sobra.
  - `gh_missing_is_none`: `find_in(&[vazio])` é `None`.
  - `environment_is_passed_through_except_pagers`: o filho recebe `GH_PAGER=`, `PAGER=cat`, `NO_COLOR=1`, `GH_PROMPT_DISABLED=1`.
- [ ] **Step 4: implementar `run.rs` e `lib.rs`**. `run.rs` segue o desenho de `crates/providers/src/cli.rs` (grupo de processos próprio, prazo, leitura limitada a 32 MB), sem depender daquele crate; stdin fechado.
- [ ] **Step 5: portões e commit** (`feat(github): adaptador de leitura pelo gh`).

---

### Task 4: Casos de uso de repositório, leitura e aviso de vencido

**Files:**
- Create: `crates/core/src/usecases/repos.rs`, `crates/core/src/usecases/tests/repos.rs`
- Modify: `crates/core/src/usecases/mod.rs`, `crates/core/src/project_view.rs`

**Interfaces:**
- Consumes: Tasks 1 e 2; `create_project`, `standings`, `load_project` do plano 1.
- Produces:

```rust
pub enum RepoError { NotAProject, NameTaken, Store(StoreError) }

pub async fn link_repo<S: Store + Repos, C: Clock>(store: &S, clock: &C, project: EntityId, repo: &RepoRef) -> Result<(), RepoError>;
pub async fn unlink_repo<S: Store + Repos, C: Clock>(store: &S, clock: &C, project: EntityId, repo: &RepoRef) -> Result<(), RepoError>;
/// Cria um projeto com o nome do repositório (a parte depois da barra) e liga. NameTaken se já há projeto com esse nome.
pub async fn import_repo<S: Store + Repos, C: Clock>(store: &S, clock: &C, repo: &RepoRef) -> Result<EntityId, RepoError>;

pub struct ReadReport {
    pub read: Vec<(RepoRef, usize)>,            // repositório, quantos itens abertos
    pub closed: Vec<HostItem>,                  // estavam abertos no cache e agora não estão
    pub failed: Vec<(RepoRef, HostError)>,
}
/// Lê os repositórios ligados (todos, ou só os de `project`). Para cada um: itens abertos; os que
/// estavam abertos no cache e não vieram são lidos um a um para saber como fecharam. Um repositório
/// que falha não interrompe os outros e mantém o cache como estava. Nunca escreve no GitHub.
pub async fn read_host<S: Store + Repos, H: CodeHost, C: Clock>(store: &S, host: &H, clock: &C, project: Option<EntityId>) -> Result<ReadReport, StoreError>;
```

`ProjectView` ganha dois campos e `load_project` passa a exigir `S: Store + Repos`:

```rust
pub struct HostItemView { pub item: HostItem, pub citing: Vec<Claim> }   // itens vigentes que o citam
pub struct ProjectView {
    … os cinco grupos de hoje …
    /// Issues e PRs abertos dos repositórios ligados, do atualizado por último para o primeiro.
    pub host_items: Vec<HostItemView>,
    /// Itens vigentes do projeto com aviso: (id do item, issue ou PR que fechou depois dele).
    pub stale: Vec<(ClaimId, HostItem)>,
}
```

- [ ] **Step 1: testes que falham** (`usecases/tests/repos.rs`, com `MemStore` e `FakeHost`):
  - `import_creates_the_project_and_links`; `import_with_a_taken_name_is_name_taken` (o projeto `site` já existe); `link_to_a_person_is_not_a_project`.
  - `read_stores_open_items_and_reports_counts`.
  - `an_item_that_left_the_open_list_is_read_alone`: `acme/site#12` aberto no cache, ausente na lista nova → uma chamada `item`, cache passa a `Closed`, aparece em `closed`.
  - `a_failing_repo_does_not_stop_the_others`: `acme/site` devolve `NotFound`, `acme/api-de-notas` lê; `failed` traz o primeiro, o cache do primeiro fica igual, `last_read` só muda no segundo.
  - `host_unavailable_fails_every_repo_and_changes_nothing`.
  - `read_of_one_project_touches_only_its_repos` (pelas `calls()` do `FakeHost`).
  - Em `project_view.rs`: `view_lists_open_items_with_their_citing_claims`; `stale_only_when_closed_after_the_item` no nível da visão (item das 14h citando `acme/site#12` fechado às 15h → em `stale`; fechado às 13h → fora; reaberto → fora); `a_superseded_claim_is_never_stale`.
- [ ] **Step 2: implementar** `repos.rs` e a extensão de `project_view.rs`. A entidade citada é achada pelo nome `dono/repo#número` com tipo `Issue` ou `PullRequest`.
- [ ] **Step 3: ajustar quem chama `load_project`** (cli e testes) ao novo limite de tipo.
- [ ] **Step 4: portões e commit** (`feat(core): ligar repositórios, ler issues e PRs, aviso de vencido`).

---

### Task 5: Issues e PRs voltam a ser entidades das notas

**Files:**
- Modify: `crates/core/src/host.rs`, `crates/core/src/response.rs`, `crates/core/src/prompt.rs`, `crates/core/src/usecases/{structure.rs,batch.rs,gather.rs}`, `crates/core/src/usecases/tests/*`, `crates/core/tests/fixtures/responses/` (duas respostas novas)

**Interfaces:**
- Consumes: `Repos`, `HostItem`, `ItemRef` (Tasks 1–2).
- Produces:

```rust
// host.rs — pura
/// Até `cap` itens para o prompt: primeiro os citados no texto (`mentioned`), depois os abertos do
/// atualizado por último para o primeiro; sem repetição.
pub fn pick_host_items(cached: Vec<HostItem>, mentioned: &[ItemRef], cap: usize) -> Vec<HostItem>;
pub const HOST_ITEM_CAP: usize = 40;

// response.rs — o terceiro parâmetro vira uma struct
pub struct Known<'a> { pub projects: &'a [&'a str], pub host_items: &'a [HostItem] }
pub fn parse_response(raw: &str, candidate_count: usize, known: &Known) -> Result<Draft, ResponseError>;

// prompt.rs
pub struct PromptInput<'a> { …, pub host_items: &'a [HostItem] }
```

Regras:
- `structure_next` (e `retry`, `answer`) passam a exigir `S: Store + Repos`.
- **Marcações no texto:** `dono/repo#12` cita aquele item. `#12` sozinho cita o item 12 do repositório ligado ao projeto marcado na mesma nota, quando esse projeto tem exatamente um repositório ligado; fora disso `#12` continua não sendo marcação (o modelo ainda pode ligar pelo título). `tags()` devolve essas citações num terceiro retorno ou numa função irmã `item_tags()`, à escolha de quem implementa, com teste.
- **Quais itens o modelo vê:** os do cache dos repositórios ligados aos projetos marcados; sem projeto marcado, os de todos os repositórios ligados; passados por `pick_host_items` com `HOST_ITEM_CAP`. Linha no prompt: `acme/site#12 [issue, aberta] Migração do banco não é só cópia` (estados: `aberta`/`fechada` para issue, `aberto`/`fechado`/`entrou` para PR; título numa linha só). Seção `Issues e PRs:`; sem itens, a seção não aparece.
- **Contrato do prompt** (`CONTRACT`): troca a frase "Issues e PRs não são entidades: não os emita" por: em `entities`, `kind` pode ser `issue` ou `pull_request`, com `name` exatamente como na lista (`dono/repo#número`); só da lista. O exemplo do contrato continua passando no parser (`contract_example_parses`).
- **Parser:** entidade `issue`/`pull_request` cujo nome está em `known.host_items` (sem caixa) entra no `Draft` com o tipo do cache; fora da lista é descartada (a nota não falha).
- **Lote:** `resolve_entity` aceita `Issue` e `PullRequest`: reaproveita pelo nome ou cria no lote, com o nome canônico do cache. Um item que só cita uma issue continua indo para "Notas sem projeto" se não tiver projeto (regra do plano 1) — exceto quando a issue é de um repositório ligado a um único projeto: aí o item ganha esse projeto.
- **Candidatas:** itens vigentes que citam a mesma issue/PR entram nas candidatas junto com os do projeto (em `gather.rs`), para que "fechamos a #12" possa concluir a tarefa ligada a ela.

- [ ] **Step 1: testes que falham**
  - `host.rs`: `mentioned_items_come_first_then_open_by_update`, `cap_drops_the_least_recently_updated`, `closed_items_enter_only_when_mentioned`.
  - `response.rs`: `issue_from_the_list_becomes_an_entity`; `unknown_issue_is_dropped_and_kind_comes_from_the_cache` (resposta gravada `issue_unknown_and_wrong_kind.json`: cita `acme/site#99`, que não está na lista, e `acme/site#7` como `issue` sendo PR → o item fica só com `acme/site#7` como `PullRequest`); `issue_name_matches_without_case`.
  - `prompt.rs`: `lists_host_items_one_per_line`, `no_section_without_items`, `contract_example_parses`, `custom_guidance_keeps_the_contract` (continuam passando).
  - `structure.rs` (casos de uso): `a_note_citing_an_issue_stores_the_entity_once` (duas notas citando `acme/site#12` → uma entidade); `bare_number_resolves_with_a_single_linked_repo`; `bare_number_is_not_a_tag_with_two_repos`; `an_item_citing_only_an_issue_goes_to_its_project`; `claims_citing_the_same_issue_are_candidates`; `without_linked_repos_the_prompt_is_unchanged` (o prompt de uma nota num banco sem repositórios é idêntico, byte a byte, ao de antes desta task — fixa que quem não usa GitHub não muda).
- [ ] **Step 2: implementar** na ordem: `pick_host_items`, parser, prompt, `tags`, `assemble_prompt`, `batch`, `gather`.
- [ ] **Step 3: atualizar chamadas** de `parse_response` e de `structure_next` (cli, testes, `store-sqlite/tests/usecases.rs`).
- [ ] **Step 4: portões e commit** (`feat(core): notas citam issues e PRs dos repositórios ligados`).

---

### Task 6: `ibid github …`, a visão do projeto e o `AGENTS.md`

**Files:**
- Modify: `crates/cli/Cargo.toml`, `crates/cli/src/{main.rs,messages.rs}`, `crates/cli/tests/end_to_end.rs`, `AGENTS.md`

**Interfaces:**
- Consumes: Tasks 1–5; `GhHost::find_in`, `logged_in`.
- Produces (comandos; todo texto em `messages.rs`, ajuda em português sem marcadores em inglês, como o teste `every_help_screen_is_free_of_english_placeholders` já exige):

| Comando | O que faz |
|---|---|
| `ibid github` | Diz se o `gh` foi encontrado e se está com login, e lista os repositórios ligados com a data da última leitura. |
| `ibid github repos` | Lista os repositórios a que a conta tem acesso; marca os já ligados. |
| `ibid github import <dono/repo>` | Cria um projeto com o nome do repositório, liga e lê as issues e os PRs dele. |
| `ibid github link <projeto> <dono/repo>` | Liga um repositório a um projeto que já existe e lê. |
| `ibid github unlink <projeto> <dono/repo>` | Desliga. Não apaga notas nem itens. |
| `ibid github read [projeto]` | Lê de novo issues e PRs dos repositórios ligados. |
| `ibid show <projeto>` | Ganha a seção "Issues e PRs abertos" (cada um com os itens que o citam) e a marca `[possivelmente vencido: acme/site#12 fechou]` nos itens com aviso. |

Frases fixas (as demais ficam com quem implementa, na mesma regra de texto):
- Sem `gh`: `Não encontrei o programa gh. O ibid usa o gh para ler issues e PRs do GitHub; sem ele, o resto funciona normalmente.`
- Sem login: `O gh está instalado, mas sem login. Rode \`gh auth login\` e tente de novo.`
- Depois de ler: `Li 12 issues e 3 PRs de acme/site.` e, quando algo fechou: `Fecharam desde a última leitura: acme/site#12 (Migração do banco).`
- Falha de um repositório: `Não consegui ler acme/site: o repositório não existe ou a sua conta não tem acesso.`

`ibid note`, `retry` e `answer` não leem o GitHub: usam o cache. Só os comandos `github` chamam o `gh`.

- [ ] **Step 1: testes de ponta a ponta que falham** (com `gh` falso no PATH do processo filho e `IBID_FAKE_RESPONSE`):
  - `without_gh_everything_else_works`: PATH sem `gh` → `note`, `show`, `search` iguais ao plano 1; `ibid github` imprime a frase "Não encontrei o programa gh…" e sai com 0; `ibid github read` sai com 1 e a mesma explicação.
  - `gh_without_login_says_how_to_log_in`.
  - `import_creates_links_and_reads`; `import_with_a_taken_name_points_to_link` (a frase manda usar `ibid github link`).
  - `a_note_citing_an_issue_shows_under_it`: importa, anota com resposta falsa que cita `acme/site#12`, `show site` lista a issue com o item embaixo.
  - `closing_an_issue_marks_the_item`: segunda leitura com o `gh` falso devolvendo a lista sem a #12 e a #12 fechada → `read` imprime "Fecharam desde a última leitura…" e `show` marca o item.
  - `read_reports_a_repo_it_could_not_read_and_keeps_going` (saída 1, os outros lidos).
  - `unlink_keeps_notes_and_items`.
  - `no_command_writes_to_github`: ao fim de um roteiro com todos os comandos, o arquivo de argv do `gh` falso só tem as quatro formas da Task 3.
  - `every_help_screen_is_free_of_english_placeholders` passa com os comandos novos.
- [ ] **Step 2: implementar** os comandos; `show` usa os campos novos de `ProjectView`.
- [ ] **Step 3: `AGENTS.md`**: o crate `github` existe (`CodeHost` pelo `gh`); a porta `Repos`; o invariante "o ibid só lê o GitHub" com a lista de argumentos proibidos; a exceção do cache nas tabelas só de inserção; linha nova na tabela "que mudança vai em qual crate".
- [ ] **Step 4: portões e commit** (`feat(cli): comandos do GitHub e issues na visão do projeto`).


### Task 7: Resposta do Claude por esquema JSON (acrescentada depois da revisão)

**O quê:** o provedor `claude` passa `--json-schema` com `RESPONSE_SCHEMA` (`crates/core/src/prompt.rs`), e lê a resposta de `structured_output` no envelope; sem ele (ausente, null, texto ou lista), cai para `result`. Um envelope com `is_error: true` é erro mesmo com `structured_output`.

**Por quê:** o CLI valida a forma da resposta antes de devolvê-la, e o modelo erra menos chaves, tipos e enums. O esquema exige rótulos `cN`, `due` como `AAAA-MM-DD` ou null e textos e nomes não vazios; essas restrições ficam só no `RESPONSE_SCHEMA`, para tirar sem mexer em mais nada. O core continua validando tudo ao ler (`parse_response`): o esquema é uma ajuda, não a garantia.

**Testes:** os enums do esquema são conferidos contra os enums do Rust, todo objeto é fechado com todos os campos obrigatórios, o exemplo do `CONTRACT` só usa chaves do esquema; respostas reais do `claude` (com e sem esquema, e um erro) estão gravadas em `crates/providers/tests/fixtures/` e passam pela leitura e pela validação do core.

---

## Self-review

- Spec › GitHub: listar repositórios e escolher (T3, T6), projeto com um ou mais repositórios (T1, T4), issues e PRs abertos na tela do projeto com os itens que os citam (T4, T6), sugestão ao digitar `#` (é da UI: o plano 3 lê `host_items` e `repos_of_project`), issues e PRs citados viram entidades com título e estado (T5; título e estado no cache), aviso de vencido (T4, T6), sem `gh` o app funciona (T6). Login pelo navegador: fora, com motivo no cabeçalho.
- Frequência de leitura (deixada a quem implementa pelo spec): neste plano, só por comando; a UI decide a leitura automática no plano 3.
- Tipos conferidos entre tasks: `RepoRef`, `ItemRef`, `HostItem`, `Repos`, `CodeHost`, `Known`, `ReadReport`, `ProjectView.host_items/stale`.
