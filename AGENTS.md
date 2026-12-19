# AGENTS.md — ibid

Regras para quem edita este repositório (pessoas e modelos de IA). O design completo está em `docs/superpowers/specs/2026-12-18-notas-design.md`.

## Direção das dependências

```
crates/
  core/           tipos, regras puras, portas (traits) e casos de uso. Sem I/O.
  store-sqlite/   adaptador da porta Store
  providers/      adaptadores da porta Structurer: claude, opencode, cursor-agent
  github/         adaptador da porta CodeHost, via gh
  ui/             app em Rune; fala só com os casos de uso do core
  cli/            programa `ibid` de linha de comando; fala só com os casos de uso do core
```

- `core` não depende de nenhum outro crate do workspace, nem de `rusqlite`, `std::process`, `std::fs` ou `std::net`.
- Os adaptadores dependem só de `core`.
- Só `ui` e `cli` conhecem todos: são as raízes de composição, e é neles que as peças são ligadas.
- As portas são assíncronas (`async fn` nativo, com `#[allow(async_fn_in_trait)]`) e falíveis. Sem runtime assíncrono no `core` e sem `async-trait`.

## As sete regras

1. **Regras puras no `core`:** calcular o estado atual, validar a resposta do modelo, escolher candidatas e montar a visão de um projeto são funções sem I/O, testadas sem dublês.
2. **Estados inválidos não compilam:** identificadores com tipo próprio para cada coisa, enums para tipo de afirmação e de relação, sem strings soltas.
3. **Um conjunto de testes de contrato por porta:** todo adaptador de `Store`, presente ou futuro, passa pelos mesmos testes.
4. **Respostas reais de modelos gravadas como arquivos de teste,** incluindo as malformadas, para testar a leitura do JSON sem chamar modelo.
5. **Interface conferida pelo modo headless do Rune.**
6. **Portões automáticos:** `cargo fmt`, `clippy` sem avisos e testes, rodados antes de qualquer mudança ser aceita.
7. **Este `AGENTS.md` na raiz** com as regras acima e onde cada tipo de mudança deve ser feita.

## Portões (rode os três antes de aceitar uma mudança)

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Invariantes

- Tabelas de mensagens, afirmações, entidades, relações e retratações só recebem INSERT. A única exceção é a exclusão definitiva.
- Identificadores são UUIDv7, um tipo por coisa; toda linha guarda `device_id`.
- Uma mensagem do usuário nunca se perde: é gravada antes de qualquer outra coisa.
- CLIs de modelo são chamadas com ferramentas desligadas.
- O modelo nunca cria projetos; pode criar pessoas e tópicos.
- Sem texto de UI no `core`: erros são enums.
- Dados de teste em português com acentos ("ação", "não é só", "migração").

## Que mudança vai em qual crate

| Mudança | Crate |
|---|---|
| Novo tipo de domínio, id, enum, regra pura | `core` |
| Nova porta (trait) ou caso de uso | `core` |
| Esquema SQL, migração, consultas | `store-sqlite` |
| Nova CLI de modelo, prompt, leitura da resposta | `providers` (validação da resposta em `core`) |
| Issues e PRs via `gh` | `github` |
| Telas, componentes, ligação das peças | `ui` |
| Comandos, argumentos e textos da linha de comando | `cli` |
