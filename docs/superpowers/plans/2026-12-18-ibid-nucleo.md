# ibid · núcleo sem interface · Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Do terminal, escrever uma nota, vê-la ser quebrada em itens por um modelo via CLI, gravada em SQLite, consultada por projeto e por texto, e desfeita, sem nenhuma interface gráfica.

**Architecture:** Portas e adaptadores com núcleo funcional. `ibid-core` tem tipos, regras puras, portas (traits) e casos de uso, sem I/O. `ibid-store-sqlite` e `ibid-providers` implementam as portas. `ibid-cli` é um binário de desenvolvimento que liga tudo; a UI em Rune (plano 3) vai ligar as mesmas peças.

**Tech Stack:** Rust 1.99.1, edição 2024. `rusqlite` (feature `bundled`, que inclui FTS5), `serde`/`serde_json`, `uuid` (feature `v7`), `chrono`, `thiserror`, `sha2`, `pollster` (só em testes e no CLI). Sem runtime assíncrono: as portas são `async fn`, os adaptadores locais executam de forma síncrona dentro delas.

**Spec:** `docs/superpowers/specs/2026-12-18-notas-design.md`. Vocabulário: o spec chama a unidade de "afirmação"; no código ela é `Claim`; na interface ela é "item" (ver `DESIGN.md`).

**Este é o plano 1 de 4.** O spec cobre subsistemas independentes, então cada um tem seu plano e entrega software que funciona sozinho:

1. **Núcleo** (este): core, SQLite, provedores, CLI de desenvolvimento.
2. **GitHub:** porta `CodeHost`, adaptador `gh`, login pelo navegador, cache de issues e PRs, aviso de "possivelmente vencida".
3. **Chat em Rune:** a tela de `design/telas/chat/`, com os componentes de `design/guia/`.
4. **Demais telas:** primeira abertura, projetos, projeto, item, busca, ajustes.

## Global Constraints

- A pasta ainda não é um repositório git. A Task 1 roda `git init`. **Commit só acontece se o dono do projeto pedir**; os passos "Commit" abaixo ficam pendentes da autorização dele, uma vez, para o plano inteiro.
- `cargo` fica em `~/.cargo/bin/cargo` (não está no PATH).
- Portões, rodados ao fim de toda task: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- `ibid-core` não depende de nenhum outro crate do workspace nem de `rusqlite`, `std::process`, `std::fs` ou `std::net`. Adaptadores dependem só de `ibid-core`.
- Tabelas de mensagens, itens, entidades, relações e retratações só recebem `INSERT`. A única exceção é o apagar definitivo (Task 8).
- Identificadores são UUIDv7 com tipo próprio por coisa; toda linha guarda `device_id`.
- Tipos de item e de relação são enums. Nenhuma `String` solta atravessa uma porta para dizer "tipo".
- O modelo nunca cria projetos. Pode criar pessoas e assuntos.
- Uma mensagem do usuário nunca se perde: ela é gravada antes de qualquer outra coisa acontecer.
- Os CLIs dos modelos são chamados com ferramentas desligadas.
- Nenhum texto de interface no core: erros são enums; quem traduz é a camada de cima (pt-BR e inglês).
- Dados de teste em português com acentos ("ação", "não é só", "migração").

## Review Focus

1. **O app fecha entre gravar a mensagem e organizar.** Ao reabrir, a mensagem em `Waiting` é retomada, na ordem. Teste na Task 6 (`resumes_waiting_messages_after_restart`).
2. **O modelo devolve o JSON embrulhado** em cerca de código ou com prosa antes e depois. O parser extrai o objeto. Teste na Task 3 (`accepts_fenced_and_prefixed_json`).
3. **A relação aponta para algo que não estava entre as candidatas**, para si mesma ou para um rótulo inexistente. A resposta inteira é rejeitada e a mensagem fica `Unstructured`. Teste na Task 3 (`rejects_relation_outside_candidates`).
4. **Busca com caracteres que quebram a sintaxe do FTS5** (`"`, `#notas`, `c++`, `*`, só espaços). A busca devolve resultado ou vazio, nunca erro. Teste no contrato da Task 5 (`search_survives_fts_syntax`).
5. **A mesma mensagem é organizada duas vezes** (nova tentativa manual enquanto a automática ainda roda). Só um resultado é gravado. Teste na Task 6 (`structuring_twice_stores_once`).

---

## Estrutura de arquivos

```
Cargo.toml                         workspace, [workspace.lints], [workspace.dependencies]
rust-toolchain.toml                channel = "1.99.1", components clippy e rustfmt
AGENTS.md                          regras do spec › "Arquitetura do código" e onde mexer
crates/core/src/
  lib.rs                           reexporta os módulos
  ids.rs                           newtypes de identificador
  model.rs                         Message, Claim, Entity, Relation, Retraction, enums
  state.rs                         current_claims (pura)
  response.rs                      parse_response (pura): JSON do modelo -> Structured
  candidates.rs                    pick_candidates (pura)
  prompt.rs                        build_prompt (pura), DEFAULT_PROMPT
  project_view.rs                  project_view (pura)
  ports.rs                         traits Store, Structurer, Clock; erros
  usecases/{capture,structure,undo,question,entities,delete,search}.rs
  testing/{mem_store,fakes,store_contract}.rs    atrás da feature "testing"
crates/core/tests/fixtures/responses/*.json      respostas de modelo, boas e ruins
crates/store-sqlite/src/{lib.rs,schema.sql,attachments.rs}
crates/store-sqlite/tests/contract.rs
crates/providers/src/{lib.rs,cli.rs,claude.rs,opencode.rs,cursor.rs,detect.rs}
crates/cli/src/main.rs             binário `ibid`
```

---

### Task 1: Workspace, portões e tipos do domínio

**Files:**
- Create: `Cargo.toml`, `rust-toolchain.toml`, `.gitignore` (`/target`), `AGENTS.md`, `crates/core/Cargo.toml`, `crates/core/src/{lib.rs,ids.rs,model.rs}`

**Interfaces:**
- Produces (`ibid_core::ids`): `MessageId`, `ClaimId`, `EntityId`, `RelationId`, `RetractionId`, `QuestionId`, `DeviceId`, cada um `struct X(pub Uuid)` com `Copy, Eq, Hash, Ord, Serialize, Deserialize` e `fn new(at: DateTime<Utc>) -> Self` (UUIDv7 do instante).
- Produces (`ibid_core::model`):

```rust
pub enum ClaimKind { Decision, Task, Question, Fact, Idea }          // serde: "decision", "task", "question", "fact", "idea"
pub enum RelationKind { Supersedes, Concludes, Relates }             // serde: "supersedes", "concludes", "relates"
pub enum EntityKind { Project, Issue, PullRequest, Person, Topic }   // serde snake_case
pub enum Author { User, Model { provider: String, model: String } }
pub enum MessageState { Waiting, Structured, Unstructured(StructureFailure), AwaitingAnswer }
pub enum StructureFailure { ProviderUnavailable, Timeout, InvalidResponse, Cancelled }
pub struct Message { pub id: MessageId, pub device: DeviceId, pub text: String, pub sent_at: DateTime<Utc>, pub attachments: Vec<AttachmentRef> }
pub struct AttachmentRef { pub sha256: String, pub mime: String }
pub struct Entity { pub id: EntityId, pub kind: EntityKind, pub name: String }
pub struct Claim { pub id: ClaimId, pub device: DeviceId, pub message: MessageId, pub kind: ClaimKind, pub text: String,
                   pub entities: Vec<EntityId>, pub created_at: DateTime<Utc>, pub due: Option<NaiveDate>,
                   pub author: Author, pub pending_on: Option<QuestionId> }
pub struct Relation { pub id: RelationId, pub kind: RelationKind, pub from: ClaimId, pub to: ClaimId, pub message: MessageId, pub created_at: DateTime<Utc> }
pub enum RetractionTarget { Claim(ClaimId), Relation(RelationId), Retraction(RetractionId) }
pub struct Retraction { pub id: RetractionId, pub target: RetractionTarget, pub at: DateTime<Utc> }
pub struct Question { pub id: QuestionId, pub message: MessageId, pub text: String, pub options: Vec<String> }
pub const INBOX_NAME: &str = "inbox";   // projeto reservado; a UI mostra "Notas sem projeto"
```

- [ ] **Step 1:** `git init`. Criar o workspace com `members = ["crates/*"]`, `resolver = "3"`, `[workspace.lints.rust] unsafe_code = "forbid"`, `[workspace.lints.clippy] all = "deny"`. `cargo new --lib crates/core --name ibid-core`; `cargo add -p ibid-core serde --features derive`, `serde_json`, `uuid --features v7,serde`, `chrono --features serde`, `thiserror`.
- [ ] **Step 2: Teste que falha**, em `model.rs`:

```rust
#[test] fn kinds_serialize_as_lowercase_words() {
    assert_eq!(serde_json::to_string(&ClaimKind::Decision).unwrap(), "\"decision\"");
    assert_eq!(serde_json::from_str::<RelationKind>("\"supersedes\"").unwrap(), RelationKind::Supersedes);
    assert!(serde_json::from_str::<ClaimKind>("\"opinion\"").is_err());
}
#[test] fn ids_sort_by_time() {
    let t = |s| DateTime::parse_from_rfc3339(s).unwrap().to_utc();
    assert!(MessageId::new(t("2026-12-18T14:02:00Z")) < MessageId::new(t("2026-12-18T14:03:00Z")));
}
```

- [ ] **Step 3:** `cargo test -p ibid-core`. Esperado: não compila (tipos não existem).
- [ ] **Step 4:** Implementar `ids.rs` (uma macro `id!(Name)` para os sete tipos) e `model.rs` conforme as assinaturas acima.
- [ ] **Step 5:** Escrever `AGENTS.md`: a direção das dependências, as sete regras de "Arquitetura do código" do spec, os três comandos dos portões, e a tabela "que mudança vai em qual crate".
- [ ] **Step 6:** Rodar os três portões. Esperado: tudo passa.
- [ ] **Step 7: Commit** (`chore: workspace e tipos do domínio`).

### Task 2: Estado atual (regra pura)

**Files:** Create `crates/core/src/state.rs`

**Interfaces:**
- Consumes: `Claim`, `Relation`, `Retraction`, `RetractionTarget`, `RelationKind`.
- Produces:

```rust
pub enum Standing { Current, SupersededBy(ClaimId), ConcludedBy(ClaimId), Retracted, Pending(QuestionId) }
pub fn standing(claims: &[Claim], relations: &[Relation], retractions: &[Retraction]) -> HashMap<ClaimId, Standing>;
pub fn current_claims<'a>(claims: &'a [Claim], relations: &[Relation], retractions: &[Retraction]) -> Vec<&'a Claim>; // ordenado por created_at
```

Regras: uma retratação está ativa se nenhuma retratação ativa aponta para ela (refazer = retratar a retratação). Relação retratada não conta. Relação cujo `from` está `Retracted` ou `Pending` não conta. `Relates` nunca muda o estado. Precedência quando mais de uma vale: `Retracted` > `Pending` > `SupersededBy` > `ConcludedBy` > `Current`.

- [ ] **Step 1: Testes que falham** (um helper `claim(n)`, `rel(kind, from, to)`, `retract(target)`):

```rust
#[test] fn superseded_claim_is_not_current()            // a; b supersedes a  => current == [b]
#[test] fn concluded_task_is_not_current()              // task a; b concludes a => current == [b]
#[test] fn relates_changes_nothing()                    // a; b relates a => current == [a, b]
#[test] fn undoing_a_claim_restores_what_it_superseded()// a; b supersedes a; retract(Claim b) => current == [a]
#[test] fn undoing_a_relation_keeps_both_claims()       // a; b supersedes a; retract(Relation r) => current == [a, b]
#[test] fn redo_is_retracting_the_retraction()          // ...; x = retract(Claim b); retract(Retraction x) => current == [b]
#[test] fn pending_claim_supersedes_nothing_yet()       // b.pending_on = Some(q); b supersedes a => current == [a], standing[b] == Pending(q)
#[test] fn chain_keeps_only_the_last()                  // c supersedes b supersedes a => current == [c]
```

- [ ] **Step 2:** `cargo test -p ibid-core state`. Esperado: FAIL.
- [ ] **Step 3:** Implementar `standing` e `current_claims`.
- [ ] **Step 4:** `cargo test -p ibid-core state`. Esperado: 8 passed. Portões.
- [ ] **Step 5: Commit** (`feat(core): estado atual a partir de itens, relações e retratações`).

### Task 3: Ler e validar a resposta do modelo (regra pura)

**Files:** Create `crates/core/src/response.rs`, `crates/core/tests/fixtures/responses/{ok_decision_supersedes,ok_two_claims,ok_question,ok_fenced,bad_unknown_kind,bad_relation_target,bad_not_json,bad_model_creates_project,bad_empty}.json`

**Interfaces:**
- Produces:

```rust
pub struct Draft { pub claims: Vec<DraftClaim>, pub relations: Vec<DraftRelation>, pub question: Option<DraftQuestion> }
pub struct DraftClaim { pub label: String, pub kind: ClaimKind, pub text: String, pub entities: Vec<DraftEntity>, pub due: Option<NaiveDate>, pub needs_answer: bool }
pub struct DraftEntity { pub kind: EntityKind, pub name: String }
pub enum DraftTarget { New(String), Candidate(usize) }           // "c2" ou "k3" (índice 0-based da candidata)
pub struct DraftRelation { pub kind: RelationKind, pub from: String, pub to: DraftTarget }
pub struct DraftQuestion { pub text: String, pub options: Vec<String> }
pub enum ResponseError { NotJson, UnknownKind(String), DuplicateLabel(String), UnknownLabel(String), CandidateOutOfRange(usize),
                         SelfRelation(String), EmptyText(String), UnknownProject(String), NeedsAnswerWithoutQuestion, Empty }
pub fn parse_response(raw: &str, candidate_count: usize, known_projects: &[&str]) -> Result<Draft, ResponseError>;
```

Formato que o modelo devolve (é este o contrato com o prompt da Task 4):

```json
{"claims":[{"label":"c1","kind":"decision","text":"Banco: SQLite (Postgres era exagero)",
            "entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false}],
 "relations":[{"kind":"supersedes","from":"c1","to":"k1"}],
 "question":null}
```

Regras: rótulos novos começam com `c`, candidatas são `k1`…`kN` (1-based no texto, 0-based em `Candidate`). `from` é sempre um rótulo novo. Projeto cujo nome não está em `known_projects` (comparação sem diferenciar maiúsculas) é `UnknownProject`; pessoa e assunto desconhecidos são aceitos. `claims` vazio e `question` nulo é `Empty`. `needs_answer: true` sem `question` é erro. O objeto JSON é extraído do primeiro `{` ao último `}` que formam JSON válido, ignorando cerca de código e prosa em volta.

- [ ] **Step 1:** Escrever as nove fixtures à mão, com texto em português acentuado.
- [ ] **Step 2: Testes que falham:**

```rust
#[test] fn reads_decision_that_supersedes_a_candidate() // ok_decision_supersedes, 2 candidatas => relations[0].to == Candidate(0)
#[test] fn reads_two_claims_with_due_date()             // due == 2026-12-25, entidade Person "João"
#[test] fn reads_question_and_flags_dependent_claim()   // question.options.len() == 2, claims[1].needs_answer
#[test] fn accepts_fenced_and_prefixed_json()           // ok_fenced: "Aqui está:\n```json\n{...}\n```" => Ok
#[test] fn rejects_unknown_kind()                       // Err(UnknownKind("opinion"))
#[test] fn rejects_relation_outside_candidates()        // "k5" com 2 candidatas => Err(CandidateOutOfRange(5)); "c1"->"c1" => SelfRelation
#[test] fn rejects_project_the_user_never_created()     // Err(UnknownProject("financeiro"))
#[test] fn rejects_prose_and_empty()                    // bad_not_json => NotJson; bad_empty => Empty
```

- [ ] **Step 3:** Rodar. Esperado: FAIL.
- [ ] **Step 4:** Implementar `parse_response` (struct intermediária com `#[derive(Deserialize)]` e `#[serde(deny_unknown_fields)]` desligado: campos extras são ignorados).
- [ ] **Step 5:** Rodar. Esperado: 8 passed. Portões.
- [ ] **Step 6: Commit** (`feat(core): leitura e validação da resposta do modelo`).

### Task 4: Candidatas e prompt (regras puras)

**Files:** Create `crates/core/src/candidates.rs`, `crates/core/src/prompt.rs`

**Interfaces:**
- Produces:

```rust
pub const CANDIDATE_CAP: usize = 40;
/// by_entity primeiro, depois by_text, sem repetir; só itens de mensagens anteriores a `before`; no máximo `cap`.
pub fn pick_candidates(by_entity: Vec<Claim>, by_text: Vec<Claim>, sent_at_of: &HashMap<MessageId, DateTime<Utc>>, before: DateTime<Utc>, cap: usize) -> Vec<Claim>;

pub const DEFAULT_PROMPT: &str = /* ver abaixo */;
pub struct PromptInput<'a> { pub default_prompt: &'a str, pub project_prompts: &'a [(&'a str, &'a str)], pub projects: &'a [&'a str],
                             pub people: &'a [&'a str], pub candidates: &'a [(&'a Claim, Vec<&'a str>)],   // item e nomes das entidades
                             pub message: &'a str, pub answer: Option<(&'a str, &'a str)>,                 // (pergunta, resposta)
                             pub today: NaiveDate }
pub fn build_prompt(input: &PromptInput) -> String;
```

`DEFAULT_PROMPT` diz, nesta ordem: quebre a mensagem em itens que se sustentam sozinhos; tipos permitidos; escreva o item no idioma da mensagem; use só projetos da lista e, se nenhum servir, use `inbox`; marque `supersedes` só quando o item novo torna o antigo falso, `concludes` só para tarefa ou dúvida resolvida, na dúvida use `relates`; se o item novo cobre menos projetos que o antigo que ele substituiria, pergunte; pergunte apenas quando errar custaria uma decisão válida escondida; converta datas relativas ("sexta") usando a data de hoje; responda só com o JSON do formato da Task 3. O formato é colado no prompt como exemplo. `build_prompt` imprime a data como `2026-12-18 (sexta-feira)` e as candidatas como `k1 [decision] (notas) Banco: Postgres`.

- [ ] **Step 1: Testes que falham:**

```rust
#[test] fn entity_matches_come_before_text_matches_without_duplicates()
#[test] fn never_offers_claims_from_newer_messages()    // item de mensagem enviada depois de `before` fica de fora
#[test] fn respects_the_cap()                           // 60 entram, 40 saem
#[test] fn prompt_has_weekday_candidates_and_message()  // contém "2026-12-18 (sexta-feira)", "k1 [decision] (notas) Banco: Postgres", a mensagem inteira
#[test] fn prompt_includes_project_complement_and_answer() // contém o complemento do projeto e "Resposta do usuário: muda só em api"
#[test] fn message_is_never_truncated()                 // mensagem de 200 kB aparece inteira
```

- [ ] **Step 2:** Rodar, ver falhar, implementar, rodar (6 passed), portões.
- [ ] **Step 3: Commit** (`feat(core): escolha de candidatas e montagem do prompt`).

### Task 5: Portas, dublês e contrato da Store

**Files:** Create `crates/core/src/ports.rs`, `crates/core/src/testing/{mod.rs,mem_store.rs,fakes.rs,store_contract.rs}`; Modify `crates/core/Cargo.toml` (`[features] testing = []`; `[dev-dependencies] pollster`, `ibid-core = { path = ".", features = ["testing"] }`)

**Interfaces:**
- Produces (`ibid_core::ports`):

```rust
pub enum StoreError { NotFound, Conflict, Backend(String) }
pub enum StructurerError { Unavailable, Timeout, Failed(String) }
pub struct StructureBatch { pub message: MessageId, pub claims: Vec<Claim>, pub new_entities: Vec<Entity>, pub relations: Vec<Relation>, pub question: Option<Question> }
pub struct Hit { pub claim: Claim, pub standing: Standing }

pub trait Clock { fn now(&self) -> DateTime<Utc>; }
pub trait Structurer { async fn complete(&self, prompt: &str, images: &[Vec<u8>]) -> Result<String, StructurerError>;
                       fn identity(&self) -> (String, String);  /* (provedor, modelo) */  fn accepts_images(&self) -> bool; }
pub trait Store {
    fn device(&self) -> DeviceId;
    async fn add_message(&self, m: &Message, attachments: &[(AttachmentRef, Vec<u8>)]) -> Result<(), StoreError>;
    async fn message(&self, id: MessageId) -> Result<Message, StoreError>;
    async fn message_state(&self, id: MessageId) -> Result<MessageState, StoreError>;
    async fn set_message_state(&self, id: MessageId, s: MessageState, at: DateTime<Utc>) -> Result<(), StoreError>;  // insere em message_status
    async fn oldest_waiting(&self) -> Result<Option<Message>, StoreError>;
    /// Uma transação. Devolve Conflict se a mensagem já tem itens.
    async fn commit_batch(&self, b: &StructureBatch) -> Result<(), StoreError>;
    async fn add_entity(&self, e: &Entity) -> Result<(), StoreError>;
    async fn entity_by_name(&self, kind: EntityKind, name: &str) -> Result<Option<Entity>, StoreError>;  // segue fusões, ignora maiúsculas
    async fn entities(&self, kind: EntityKind) -> Result<Vec<Entity>, StoreError>;
    async fn merge_entities(&self, from: EntityId, into: EntityId, at: DateTime<Utc>) -> Result<(), StoreError>;
    async fn claims_of_entity(&self, e: EntityId) -> Result<Vec<Claim>, StoreError>;     // já resolvendo fusões
    async fn claims_of_message(&self, m: MessageId) -> Result<Vec<Claim>, StoreError>;
    async fn relations_touching(&self, claims: &[ClaimId]) -> Result<Vec<Relation>, StoreError>;
    async fn retractions(&self) -> Result<Vec<Retraction>, StoreError>;
    async fn add_retraction(&self, r: &Retraction) -> Result<(), StoreError>;
    async fn search_text(&self, query: &str, limit: usize) -> Result<Vec<Claim>, StoreError>;
    async fn question(&self, id: QuestionId) -> Result<Question, StoreError>;
    async fn resolve_question(&self, id: QuestionId, answer: Option<&str>, at: DateTime<Utc>) -> Result<(), StoreError>; // None = descartada
    async fn setting(&self, key: &str) -> Result<Option<String>, StoreError>;
    async fn set_setting(&self, key: &str, value: &str, at: DateTime<Utc>) -> Result<(), StoreError>;
    /// Única operação que apaga. Devolve os sha256 dos anexos que ficaram órfãos.
    async fn purge_message(&self, id: MessageId, at: DateTime<Utc>) -> Result<Vec<String>, StoreError>;
}
```

- Produces (`ibid_core::testing`): `MemStore::new(device)`, `FixedClock::at("2026-12-18T14:02:00Z")` com `.advance(secs)`, `FakeStructurer::replying(vec![Ok("...json..."), Err(Unavailable)])` com `.calls() -> Vec<String>` (os prompts recebidos), e `pub fn store_contract<S: Store>(make: impl Fn() -> S)`.

Chaves de `setting` usadas pelo plano: `provider`, `model`, `default_prompt`, `project_prompt:<EntityId>`.

- [ ] **Step 1:** Escrever `ports.rs`.
- [ ] **Step 2:** Escrever `store_contract` com estes casos, cada um uma função chamada por `store_contract`:

```rust
message_round_trips_with_accents_and_attachment      // "ação não é só" + um PNG de 87 bytes
state_log_returns_the_latest                         // Waiting -> Unstructured(Timeout) -> Structured
oldest_waiting_follows_sent_order                    // três mensagens fora de ordem de inserção
commit_batch_is_atomic                               // relação para ClaimId inexistente => Err e nenhum item gravado
commit_batch_twice_is_conflict                       // segunda chamada para a mesma mensagem => Err(Conflict), contagem de itens não muda
entity_lookup_ignores_case_and_follows_merges        // "Nota" fundida em "notas": entity_by_name("NOTA") => notas
claims_of_entity_includes_merged_ones
claim_with_two_projects_shows_in_both
search_finds_by_word_and_by_accentless_word          // "migração" e "migracao" acham o mesmo item
search_survives_fts_syntax                           // "\"", "#notas", "c++", "*", "   " => Ok(_)
purge_removes_message_claims_relations_and_search    // e devolve o hash só do anexo que nenhuma outra mensagem usa
retractions_round_trip
settings_latest_value_wins
```

- [ ] **Step 3:** Implementar `MemStore` (`Mutex` sobre `Vec`s; busca por substring sem acento e sem caixa) e os dublês. Teste `mem_store_passes_contract` em `testing/mem_store.rs`.
- [ ] **Step 4:** `cargo test -p ibid-core --features testing`. Esperado: passa. Portões.
- [ ] **Step 5: Commit** (`feat(core): portas, dublês e contrato da Store`).

### Task 6: Casos de uso: capturar e organizar

**Files:** Create `crates/core/src/usecases/{mod.rs,capture.rs,structure.rs}`

**Interfaces:**
- Consumes: Tasks 2 a 5.
- Produces:

```rust
pub async fn capture<S: Store, C: Clock>(store: &S, clock: &C, text: &str, images: Vec<(String /*mime*/, Vec<u8>)>) -> Result<MessageId, StoreError>;
pub enum StructureOutcome { Nothing, Stored { message: MessageId, claims: Vec<ClaimId>, question: Option<QuestionId> }, Failed { message: MessageId, why: StructureFailure } }
/// Pega a mensagem Waiting mais antiga e a organiza. Chamado em laço por quem tem a thread de fundo.
pub async fn structure_next<S: Store, M: Structurer, C: Clock>(store: &S, model: &M, clock: &C) -> Result<StructureOutcome, StoreError>;
/// Volta uma mensagem Unstructured para Waiting.
pub async fn retry<S: Store, C: Clock>(store: &S, clock: &C, id: MessageId) -> Result<(), StoreError>;
```

`capture` recusa só texto vazio sem imagem (`StoreError::Conflict`); calcula o sha256 de cada imagem; grava com estado `Waiting`. `structure_next`: lê marcações `#nome` e `@nome` do texto (regex simples: `[#@][\p{L}\p{N}_.-]+`), resolve entidades, busca candidatas (`claims_of_entity` filtradas por `current_claims`, mais `search_text` com as 8 palavras mais longas da mensagem), chama `pick_candidates` com `before = message.sent_at`, monta o prompt (o padrão vem de `setting("default_prompt")`, ou `DEFAULT_PROMPT` se não houver; o complemento de cada projeto marcado vem de `setting("project_prompt:<EntityId>")`), chama o modelo, valida com `parse_response`, transforma o `Draft` em `StructureBatch` (cria `Entity` para pessoa e assunto novos; `Author::Model` com `model.identity()`; `pending_on` para os `needs_answer`), chama `commit_batch` e grava o estado (`Structured`, ou `AwaitingAnswer` se há pergunta). Erro do modelo ou do parser: estado `Unstructured(..)` e `Failed`. `Conflict` no `commit_batch` é tratado como sucesso silencioso (`Nothing`). Imagens só são passadas se `model.accepts_images()`.

- [ ] **Step 1: Testes que falham** (com `MemStore`, `FixedClock`, `FakeStructurer`; projeto `notas` criado antes):

```rust
#[test] fn message_is_stored_before_any_model_call()        // capture; FakeStructurer com 0 chamadas; store.message(id) existe; estado Waiting
#[test] fn stores_claims_and_supersedes_the_old_decision()  // 1ª msg => "Banco: Postgres"; 2ª => ok_decision_supersedes; current == ["Banco: SQLite (Postgres era exagero)"]
#[test] fn provider_down_keeps_message_as_unstructured()    // Err(Unavailable) => Failed{ProviderUnavailable}; mensagem intacta; retry => Waiting
#[test] fn invalid_json_keeps_message_as_unstructured()     // bad_not_json => Failed{InvalidResponse}; nenhum item
#[test] fn messages_are_structured_in_sent_order()          // 3 capturas; os prompts em FakeStructurer.calls() trazem as mensagens na ordem
#[test] fn late_message_cannot_supersede_newer_claims()     // msg A falha; msg B organizada; retry A => prompt de A não lista o item de B
#[test] fn resumes_waiting_messages_after_restart()         // capture; recriar os casos de uso sobre o mesmo store; structure_next => Stored
#[test] fn structuring_twice_stores_once()                  // dois structure_next sobre a mesma mensagem (segunda força Waiting de novo) => 1 conjunto de itens
#[test] fn untagged_message_can_land_in_inbox()             // resposta com project "inbox" => item ligado ao projeto INBOX_NAME, criado se não existir
#[test] fn question_leaves_dependent_claim_pending()        // ok_question => estado AwaitingAnswer; item dependente com standing Pending; o outro Current
#[test] fn images_go_only_to_models_that_accept_them()
```

- [ ] **Step 2:** Rodar, ver falhar, implementar, rodar (11 passed), portões.
- [ ] **Step 3: Commit** (`feat(core): capturar e organizar mensagens`).

### Task 7: Casos de uso: desfazer, refazer e perguntas

**Files:** Create `crates/core/src/usecases/{undo.rs,question.rs}`

**Interfaces:**
- Produces:

```rust
pub enum UndoError { NothingToUndo, Blocked { by: ClaimId }, Store(StoreError) }
/// Retrata todos os itens e relações que saíram da mensagem. Bloqueado se um item dela já foi substituído ou concluído por item de outra mensagem.
pub async fn undo_message<S: Store, C: Clock>(store: &S, clock: &C, id: MessageId) -> Result<Vec<RetractionId>, UndoError>;
pub async fn redo_message<S: Store, C: Clock>(store: &S, clock: &C, id: MessageId) -> Result<(), UndoError>;
/// Resolve a pergunta e devolve a mensagem para Waiting; a próxima organização recebe (pergunta, resposta) no prompt e só completa os itens pendentes.
pub async fn answer<S: Store, C: Clock>(store: &S, clock: &C, q: QuestionId, text: &str) -> Result<(), StoreError>;
/// Descarta a pergunta: os itens pendentes dela são retratados; a mensagem vira Structured.
pub async fn dismiss<S: Store, C: Clock>(store: &S, clock: &C, q: QuestionId) -> Result<(), StoreError>;
```

Na segunda chamada (após `answer`), `structure_next` não cria de novo os itens já gravados: o `commit_batch` dessa rodada substitui os itens pendentes por itens novos e retrata os pendentes na mesma transação. Para isso `StructureBatch` ganha `pub retractions: Vec<Retraction>` e `commit_batch` aceita uma mensagem que já tem itens quando todos os existentes ainda válidos estão `Pending` ou quando `retractions` não é vazio.

- [ ] **Step 1: Testes que falham:**

```rust
#[test] fn undo_restores_the_superseded_decision()      // após desfazer a msg 2, current == ["Banco: Postgres"]
#[test] fn redo_brings_it_back()
#[test] fn undo_is_blocked_when_a_later_note_built_on_it() // tarefa da msg 1 concluída pela msg 2 => undo(msg 1) == Err(Blocked{..})
#[test] fn undo_of_unstructured_message_is_nothing_to_undo()
#[test] fn answering_completes_the_pending_claim()      // prompt da 2ª chamada contém pergunta e resposta; pendente retratado; novo item Current; estado Structured
#[test] fn dismissing_drops_only_the_pending_claim()
```

- [ ] **Step 2:** Ajustar o caso `commit_batch_twice_is_conflict` do contrato para a regra nova e acrescentar `commit_batch_can_replace_pending_claims`. Rodar, ver falhar, implementar (core e `MemStore`), rodar, portões.
- [ ] **Step 3: Commit** (`feat(core): desfazer, refazer e perguntas do modelo`).

### Task 8: Casos de uso: projetos, fusão, apagar, busca e visão do projeto

**Files:** Create `crates/core/src/usecases/{entities.rs,delete.rs,search.rs}`, `crates/core/src/project_view.rs`

**Interfaces:**
- Produces:

```rust
pub enum NameError { Empty, Reserved, Taken, Store(StoreError) }                       // Reserved: "inbox"
pub async fn create_project<S: Store, C: Clock>(store: &S, clock: &C, name: &str) -> Result<EntityId, NameError>;
pub async fn merge<S: Store, C: Clock>(store: &S, clock: &C, from: EntityId, into: EntityId) -> Result<(), StoreError>;   // mesmos kinds, senão Conflict
pub async fn move_claim<S: Store, C: Clock>(store: &S, clock: &C, claim: ClaimId, to_project: EntityId) -> Result<ClaimId, StoreError>;
pub async fn purge<S: Store, C: Clock>(store: &S, clock: &C, id: MessageId) -> Result<Vec<String>, StoreError>;
pub async fn search<S: Store>(store: &S, query: &str, include_superseded: bool, limit: usize) -> Result<Vec<Hit>, StoreError>;
pub struct ProjectView { pub decisions: Vec<Claim>, pub open_tasks: Vec<Claim>, pub open_questions: Vec<Claim>, pub facts: Vec<Claim>, pub ideas: Vec<Claim> }
pub fn project_view(current: Vec<Claim>) -> ProjectView;                               // tarefas por prazo (sem prazo no fim), o resto por data
pub async fn load_project<S: Store>(store: &S, project: EntityId) -> Result<ProjectView, StoreError>;
```

`move_claim` é "editar à mão" do spec: cria um item novo igual, com `Author::User` e o projeto trocado, que substitui o antigo. Nomes de projeto: sem espaços nas pontas, comparação sem caixa.

- [ ] **Step 1: Testes que falham:**

```rust
#[test] fn project_names_are_unique_ignoring_case_and_inbox_is_reserved()
#[test] fn merged_project_shows_claims_of_both()
#[test] fn moving_from_inbox_supersedes_with_user_as_author()
#[test] fn purge_leaves_no_trace_of_the_text()          // search("senha123") vazio; store.message(id) == NotFound; decisão anterior volta a ser Current
#[test] fn search_hides_superseded_unless_asked()
#[test] fn view_groups_by_kind_and_sorts_tasks_by_due()
#[test] fn view_of_project_ignores_superseded_and_retracted()
```

- [ ] **Step 2:** Rodar, ver falhar, implementar, rodar (7 passed), portões.
- [ ] **Step 3: Commit** (`feat(core): projetos, fusão, apagar, busca e visão do projeto`).

### Task 9: Adaptador SQLite

**Files:** Create `crates/store-sqlite/{Cargo.toml,src/lib.rs,src/schema.sql,src/attachments.rs,tests/contract.rs}`

**Interfaces:**
- Consumes: `ibid_core::ports::Store`, `ibid_core::testing::store_contract`.
- Produces:

```rust
pub struct SqliteStore { /* Mutex<Connection>, DeviceId, PathBuf dos anexos */ }
impl SqliteStore {
    pub fn open(db: &Path) -> Result<Self, StoreError>;      // cria o arquivo e a pasta `<db sem extensão>.files/` ao lado
    pub fn in_memory() -> Result<Self, StoreError>;          // anexos em diretório temporário
    pub fn remove_files(&self, sha256: &[String]) -> Result<(), StoreError>;
}
impl Store for SqliteStore { /* tudo */ }
```

Esquema (`schema.sql`, aplicado por `PRAGMA user_version`; versão 1). `PRAGMA journal_mode = WAL`, `foreign_keys = ON`. Ids como `BLOB` de 16 bytes, datas como `TEXT` RFC 3339 em UTC.

```
device(id)                                           uma linha, criada na primeira abertura
messages(id PK, device_id, text, sent_at)
message_status(message_id, state, detail, at)        o mais recente por `at` vale
attachments(sha256 PK, mime, bytes)                  o conteúdo fica no disco, em <files>/<sha256>
message_attachments(message_id, sha256, position)
entities(id PK, device_id, kind, name, created_at)   UNIQUE(kind, name COLLATE NOCASE)
entity_merges(from_id, into_id, at)
claims(id PK, device_id, message_id, kind, text, created_at, due, author_provider, author_model, pending_on)   author_* nulos = usuário
claim_entities(claim_id, entity_id)
relations(id PK, device_id, kind, from_claim, to_claim, message_id, created_at)
retractions(id PK, device_id, target_kind, target_id, at)
questions(id PK, message_id, text, options_json, asked_at)
question_resolutions(question_id, answer, at)        answer nulo = descartada
settings(key, value, at)                             o mais recente por chave vale
purges(id PK, device_id, at)                         só o fato, sem conteúdo
search USING fts5(text, kind UNINDEXED, ref UNINDEXED, tokenize = "unicode61 remove_diacritics 2")   kind: 'claim' | 'message'
```

Índices: `claims(message_id)`, `claim_entities(entity_id)`, `relations(to_claim)`, `relations(from_claim)`, `message_status(message_id, at)`. `search_text` transforma a consulta em termos entre aspas duplas (aspas internas dobradas) unidos por `OR`, com `*` no último termo; consulta sem nenhum termo devolve vazio sem ir ao FTS.

- [ ] **Step 1:** `cargo new --lib crates/store-sqlite --name ibid-store-sqlite`; `cargo add -p ibid-store-sqlite rusqlite --features bundled`, `sha2`, `ibid-core --path crates/core`; dev: `ibid-core` com `features = ["testing"]`, `pollster`, `tempfile`.
- [ ] **Step 2: Testes que falham**, em `tests/contract.rs`:

```rust
#[test] fn sqlite_in_memory_passes_contract() { store_contract(|| SqliteStore::in_memory().unwrap()) }
#[test] fn sqlite_on_disk_passes_contract()   { /* um tempdir novo por chamada de make */ }
#[test] fn reopening_keeps_everything_and_the_same_device()   // open, capture + commit, drop, open => mesmas linhas, mesmo device()
#[test] fn identical_images_are_stored_once()                 // duas mensagens com o mesmo PNG => 1 arquivo em .files/
#[test] fn opening_a_corrupt_file_is_an_error_not_a_panic()   // arquivo com bytes aleatórios => Err(Backend(_)); o arquivo não é alterado
#[test] fn ten_thousand_claims_search_under_50_ms()           // #[ignore]; roda com --ignored
```

- [ ] **Step 3:** Rodar, ver falhar, implementar. Arquivo de anexo é escrito em arquivo temporário e renomeado antes de a transação fechar.
- [ ] **Step 4:** `cargo test -p ibid-store-sqlite` e `cargo test -p ibid-store-sqlite -- --ignored`. Esperado: passa. Portões.
- [ ] **Step 5: Commit** (`feat(store-sqlite): adaptador SQLite que passa no contrato`).

### Task 10: Provedores

**Files:** Create `crates/providers/{Cargo.toml,src/lib.rs,src/cli.rs,src/claude.rs,src/opencode.rs,src/cursor.rs,src/detect.rs}`, `crates/providers/tests/fixtures/{claude_ok.json,claude_error.json}`

**Interfaces:**
- Consumes: `ibid_core::ports::{Structurer, StructurerError}`.
- Produces:

```rust
pub enum ProviderKind { Claude, OpenCode, Cursor }
pub struct Detected { pub kind: ProviderKind, pub path: PathBuf, pub version: String }
pub fn detect() -> Vec<Detected>;                                    // procura `claude`, `opencode`, `cursor-agent` no PATH
pub fn models(kind: ProviderKind) -> Result<Vec<String>, StructurerError>;
pub struct CliStructurer { /* kind, model, timeout: Duration (padrão 90 s) */ }
impl CliStructurer { pub fn new(kind: ProviderKind, model: &str) -> Self; pub fn with_timeout(self, t: Duration) -> Self; }
impl Structurer for CliStructurer { /* ... */ }
// cli.rs, interno e testável sem CLI de verdade:
pub(crate) fn run(program: &Path, args: &[String], stdin: &str, timeout: Duration) -> Result<String, StructurerError>;
pub(crate) fn claude_args(model: &str) -> Vec<String>;
pub(crate) fn claude_text(stdout: &str) -> Result<String, StructurerError>;   // extrai o campo `result` do envelope JSON
```

Invocação do Claude Code, conferida com `claude --help` em 2026-12-18: `claude -p --model <modelo> --tools "" --strict-mcp-config --output-format json`, com o prompt no stdin. Processo não encontrado ou saída de erro mencionando rede ou login: `Unavailable`. Estouro de tempo: mata o processo e devolve `Timeout`. `models(Claude)` devolve a lista fixa `["sonnet", "haiku", "opus"]`; `models(OpenCode)` roda `opencode models`.

Para `opencode` (`opencode run --model <m> --format json`) e `cursor-agent` (`cursor-agent -p --output-format json --model <m>`), o modo sem ferramentas não foi confirmado: o primeiro passo de cada um é ler o `--help` e a documentação do CLI, escolher a opção que impede comandos e edição de arquivos, e escrevê-la num comentário ao lado dos argumentos. Se um deles não tiver esse modo, o adaptador não entra neste plano e isso é reportado ao dono do projeto.

- [ ] **Step 1: Testes que falham** (usam `sh` como programa falso; rodam em Linux e macOS):

```rust
#[test] fn run_returns_stdout()                         // sh -c 'cat' com stdin "ação" => "ação"
#[test] fn run_times_out_and_kills_the_child()          // sh -c 'sleep 5', timeout 200 ms => Err(Timeout) em menos de 1 s
#[test] fn missing_program_is_unavailable()
#[test] fn nonzero_exit_is_failed_with_stderr()
#[test] fn claude_args_disable_tools()                  // contém a sequência ["--tools", ""] e "--strict-mcp-config"
#[test] fn claude_text_reads_the_result_field()         // fixture claude_ok.json
#[test] fn claude_error_envelope_is_failed()            // fixture claude_error.json (is_error: true)
#[test] #[ignore] fn real_claude_structures_a_note()    // chama o CLI de verdade com DEFAULT_PROMPT + "mudamos pra sqlite #notas"; parse_response => Ok
```

- [ ] **Step 2:** Gravar as duas fixtures rodando o `claude` de verdade uma vez (uma resposta boa e uma com modelo inexistente).
- [ ] **Step 3:** Rodar, ver falhar, implementar `cli.rs`, `claude.rs`, `detect.rs`. Portões. Rodar o teste `--ignored` uma vez e colar a saída no relatório da task.
- [ ] **Step 4:** Repetir os passos 1 a 3 para `opencode.rs` (testes `opencode_args_*`, `opencode_text_*`, um `--ignored` real).
- [ ] **Step 5:** Repetir para `cursor.rs`.
- [ ] **Step 6:** Copiar três respostas reais (uma de cada CLI) para `crates/core/tests/fixtures/responses/real_*.json` e acrescentar a `response.rs` o teste `real_recorded_responses_parse`.
- [ ] **Step 7: Commit** (`feat(providers): adaptadores para claude, opencode e cursor-agent`).

### Task 11: CLI de desenvolvimento, de ponta a ponta

**Files:** Create `crates/cli/{Cargo.toml,src/main.rs,tests/end_to_end.rs}`

**Interfaces:**
- Consumes: tudo acima.
- Produces: binário `ibid`, com o banco em `$IBID_DB` ou `<pasta de dados do usuário>/ibid/ibid.db` (crate `dirs`):

```
ibid project add <nome>
ibid note <texto> [--image <arquivo>]...     grava, organiza e imprime o resultado
ibid retry <id-da-mensagem>
ibid undo <id-da-mensagem> | ibid redo <id-da-mensagem>
ibid answer <id-da-pergunta> <texto> | ibid dismiss <id-da-pergunta>
ibid show <projeto>                          a visão do projeto, agrupada por tipo
ibid search <texto> [--all]                  --all inclui os substituídos
ibid purge <id-da-mensagem> --yes
ibid providers                               o que `detect()` achou
ibid config provider|model|prompt <valor>
```

Com `IBID_FAKE_RESPONSE=<arquivo>`, `note` usa um `FakeStructurer` que responde com o conteúdo do arquivo. Sem provedor configurado, `note` grava a mensagem, avisa que ela ficou sem organizar e sai com código 0. A saída de `note` segue o desenho do cartão: uma linha por item (`decisão · notas`), `- ` e `+ ` quando substitui, e a pergunta, se houver. Texto de saída em pt-BR, num único módulo `messages`, para o i18n do plano 3 ter de onde partir.

- [ ] **Step 1: Teste que falha**, em `tests/end_to_end.rs`, rodando o binário com `IBID_DB` num tempdir:

```rust
#[test] fn a_decision_replaces_the_old_one_and_can_be_undone() {
    // project add notas
    // note "banco vai ser postgres #notas"                 (fake: uma decisão "Banco: Postgres")
    // note "mudamos pra sqlite, postgres era exagero #notas" (fake: ok_decision_supersedes)
    // show notas   => contém "Banco: SQLite", não contém "Banco: Postgres"
    // search postgres => vazio;  search postgres --all => contém "Banco: Postgres"
    // undo <2ª mensagem>;  show notas => contém "Banco: Postgres", não contém "SQLite"
}
#[test] fn note_without_provider_is_kept()                  // sem config e sem fake: sai 0, a mensagem está no banco, estado Waiting
#[test] fn purge_requires_yes()                             // sem --yes: código de saída 2 e nada apagado
```

- [ ] **Step 2:** Rodar, ver falhar, implementar `main.rs` (argumentos com `clap`, `pollster::block_on` nos casos de uso), rodar, portões.
- [ ] **Step 3: Verificação manual com modelo real**, registrada no relatório da task:

```bash
export IBID_DB=/tmp/ibid-teste.db
~/.cargo/bin/cargo run -q -p ibid-cli -- config provider claude && ~/.cargo/bin/cargo run -q -p ibid-cli -- config model sonnet
~/.cargo/bin/cargo run -q -p ibid-cli -- project add notas
~/.cargo/bin/cargo run -q -p ibid-cli -- note "banco vai ser postgres #notas"
~/.cargo/bin/cargo run -q -p ibid-cli -- note "mudamos pra sqlite, postgres era exagero. o @João revê a migração até sexta #notas"
~/.cargo/bin/cargo run -q -p ibid-cli -- show notas
```

Esperado: uma decisão vigente sobre SQLite, uma tarefa do João com prazo em 2026-12-25, e nenhuma decisão vigente sobre Postgres.

- [ ] **Step 4: Commit** (`feat(cli): ibid de linha de comando, de ponta a ponta`).

---

## O que este plano não cobre

- GitHub (plano 2), a interface em Rune (plano 3) e as demais telas (plano 4).
- A nova tentativa automática com espera crescente: aqui existe `retry` e a retomada na reabertura; o laço de fundo com temporização nasce com a UI, que é dona da thread.
- macOS e Windows: o código não assume Linux, mas só é testado nele.
- O teste do prompt contra notas reais do Slack, que depende de o dono do projeto liberar um corpus.
