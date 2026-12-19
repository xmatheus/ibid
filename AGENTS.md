# AGENTS.md — ibid

Regras para quem edita este repositório (pessoas e modelos de IA). O design completo está em `docs/superpowers/specs/2026-12-18-notas-design.md`.

## Direção das dependências

```
crates/
  core/           tipos, regras puras, portas (traits) e casos de uso. Sem I/O.
  store-sqlite/   adaptador da porta Store
  providers/      adaptadores da porta Structurer: claude, opencode, cursor-agent
  github/         adaptador da porta CodeHost: lê o GitHub pelo programa gh
  ui/             app em Rune (`ibid-ui`); fala só com os casos de uso do core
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
5. **Interface conferida pelo modo headless do Rune:** testes com `App::headless_runtime` (`crates/ui/src/testing.rs`, janela de 1280×800, cada peça achada pela `.key(..)`), sem abrir janela; imagens só com `--snap`. As cenas com notas de exemplo (`padrao`, `estados`) usam os dublês do core e só existem com a feature `scenes`, desligada no app: `cargo run -p ibid-ui --features scenes -- --snap tela.png --scene padrao`.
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
- As ligações projeto↔repositório (porta `Repos`) também só recebem INSERT: ligar e desligar são linhas, vale a última gravada.
- Exceção declarada: o cache de issues e PRs (e a data da última leitura de cada repositório) pode ser sobrescrito; é cópia do GitHub, não dado da pessoa.
- **O ibid só lê o GitHub.** O crate `github` chama apenas `gh auth status --active` e `gh api` em GET, com os parâmetros na URL. Nos argumentos nunca aparecem `-X`, `--method`, `-f`, `-F`, `--field`, `--raw-field` nem `--input` (com `-f`/`-F` o `gh` troca para POST), e nunca `gh auth token`. Testes conferem o argv exato de cada chamada, e nenhum teste roda o `gh` de verdade: usam um `gh` falso no PATH.
- Na linha de comando, só os comandos `ibid github …` chamam o `gh`; `note`, `retry`, `answer` e `show` usam o cache. A janela também chama o `gh`, pelo mesmo adaptador e só para ler: ao abrir, a cada 15 minutos e no «Tentar» do rodapé.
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
| Regra do aviso "possivelmente vencido", tipos `RepoRef`/`ItemRef`/`HostItem` | `core` |
| Ligações projeto↔repositório e cache de issues e PRs (porta `Repos`) | `store-sqlite` |
| Esquema SQL, migração, consultas | `store-sqlite` |
| Nova CLI de modelo, prompt, leitura da resposta | `providers` (validação da resposta em `core`) |
| `RESPONSE_SCHEMA` (`core/prompt.rs`): muda junto com o `CONTRACT` e com a leitura da resposta | `core` |
| Leitura de issues, PRs e repositórios pelo `gh` (só leitura) | `github` |
| Comandos `ibid github …` e a seção de issues e PRs do `show` | `cli` |
| Telas, componentes, ligação das peças | `ui` |
| Texto visível na janela, nos dois idiomas | `ui/src/i18n.rs` |
| Cores, espaços e letras | `ui/src/theme.rs`, copiados de `design/guia/tokens.css` |
| Comandos, argumentos e textos da linha de comando | `cli` |
