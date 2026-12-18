# Notas: design do plano 0→1

Data: 2026-12-18. Status: aprovado pelo dono do projeto em 2026-12-18.

Legenda: **[decidido]** veio do dono do projeto na conversa. **[proposta]** é escolha de quem escreveu este documento e pode ser revertida.

## Por que existe

Hoje as notas de projeto são digitadas em um chat do Slack. Escrever é fácil, mas depois elas ficam perdidas e bagunçadas: saem mal estruturadas e há notas que anulam outras sem que isso fique visível.

O app mantém a facilidade de escrever (abrir e digitar) e entrega o que o Slack não faz: cada nota vai parar, estruturada, em um lugar onde é encontrada depois, e o estado atual de um projeto fica claro mesmo quando uma nota contradiz outra.

## Objetivos do 0→1

- [decidido] A tela inicial é um chat. O usuário digita a nota, anexa imagens e marca coisas com `#` e `@` (projetos, issues, PRs, pessoas).
- [decidido] Um modelo, rodando por uma assinatura que o usuário já tem, decide onde e como guardar a nota, com data e metadados úteis.
- [decidido] O usuário escolhe o provedor e o modelo.
- [decidido] O modelo só pergunta quando for realmente necessário.
- [decidido] Existe um prompt padrão configurável para orientar a estruturação.
- [decidido] Uma nota pode pertencer a mais de um projeto.
- [decidido] Há histórico do que foi feito e por quem, para desfazer e entender o que aconteceu.
- [decidido] Funciona offline primeiro: sem login, sem conta, sem nada salvo em nuvem.
- [decidido] Não pode inchar nem ficar pesado com o crescimento das notas.
- [decidido] A interface nasce em pt-BR e inglês, com suporte a i18n. [proposta] As afirmações saem no idioma em que o usuário escreveu a mensagem, independentemente do idioma da interface.
- [decidido] Temas claro e escuro desde o início.
- [decidido] A interface é feita em Rune (`github.com/anomalyco/rune`) e refinada com a skill craft.

## Fora do 0→1

- [decidido] Nuvem, sincronização e cliente web. Ficam para planos seguintes, possivelmente na Cloudflare. Quando vierem, o servidor deve receber o que for necessário para um cliente web funcionar.
- [proposta] Reuniões (captura de áudio, transcrição, separação de vozes). É o plano seguinte ao 0→1.
- [proposta] Busca semântica por vetores. O 0→1 busca por entidade e por texto.
- [proposta] Vários usuários escrevendo nas mesmas notas.
- [proposta] Criar ou alterar issues e PRs no GitHub. O 0→1 só lê.

## O que faria isto falhar mesmo funcionando

- Escrever uma nota ficar mais lento ou mais trabalhoso que mandar uma mensagem no Slack.
- Uma mensagem do usuário se perder, em qualquer circunstância.
- O modelo alterar o estado de um projeto sem que o usuário veja o que mudou e consiga desfazer.
- O modelo interromper o usuário com perguntas que ele poderia ter resolvido sozinho.

## Restrições

- O modelo roda pelos CLIs das assinaturas, na máquina do usuário. Na máquina de desenvolvimento estão instalados `claude`, `opencode` e `cursor-agent`; `codex` e Antigravity não estão.
- Uma chamada ao CLI leva segundos (medido uma vez: 4,7 s no Sonnet, 11,9 s no Haiku). A estruturação nunca pode bloquear a escrita.
- Sem rede o CLI não responde, a menos que o usuário use modelo local. Capturar funciona offline; estruturar espera a rede.
- O texto das notas vai para o provedor do modelo, nos termos da assinatura do usuário. "Sem nuvem" vale para o nosso lado.
- Rune é pre-release, criado em outubro de 2026. Usa-se fixando um `rev` do branch `dev`. O projeto não aceita pull requests.
- Rust não está instalado na máquina de desenvolvimento.

## Formas de construir consideradas

| | Como funciona | Ganha | Perde |
|---|---|---|---|
| A. Markdown + git, com índice SQLite | Páginas em arquivos são a fonte da verdade | Histórico e desfazer vêm do git; agentes leem direto | A unidade é a página; contradição entre notas não é representada |
| B. SQLite com páginas e revisões | Páginas e revisões em tabelas | Um arquivo, rápido | Mesmo problema de unidade; histórico escrito à mão |
| C. Markdown dentro de cada repositório de código | Notas em `docs/` de cada projeto | Ficam junto do código | Nota entre projetos não tem casa; suja o histórico do código |
| **D. Afirmações em SQLite** | A unidade é a afirmação; páginas são visões | Contradição, histórico, autoria e notas entre projetos saem da própria estrutura | Depende de o modelo fatiar bem; agentes precisam de exportação |

[decidido] As opções A, B e C foram rejeitadas pelo dono do projeto como arquitetura ruim. A D foi proposta em resposta e é a base deste documento; a aprovação dela é a aprovação deste documento.

## Como funciona

### A unidade é a afirmação

Cada mensagem do usuário é quebrada pelo modelo em afirmações pequenas. Cada afirmação tem:

- **Tipo:** decisão, tarefa, dúvida, fato ou ideia.
- **Texto:** uma frase que se sustenta sozinha.
- **Entidades:** projetos, issues, PRs, pessoas e assuntos a que se refere. Uma afirmação pode ter várias, inclusive dois projetos.
- **Origem:** a mensagem que a gerou, guardada como o usuário digitou.
- **Autoria:** a pessoa e o modelo (provedor e nome).
- **Data** de criação e, quando houver, **prazo**.
- **Relações** com afirmações anteriores: `substitui`, `conclui`, `relaciona`.

Afirmações nunca são editadas nem apagadas. O estado atual de um projeto é o conjunto de afirmações que nenhuma outra substituiu ou concluiu e que não foram retratadas.

Desfazer é registrar uma retratação da afirmação ou da relação. Editar à mão é criar uma afirmação nova que substitui a anterior, com o usuário como único autor.

### Armazenamento

[proposta] Um único arquivo SQLite na pasta de dados do usuário. As tabelas de mensagens, afirmações, entidades, relações e retratações são a fonte da verdade e só recebem inserções. Não há registro de eventos separado: as próprias linhas são o histórico.

[proposta] Identificadores são UUIDv7 gerados no app, e cada linha guarda o dispositivo de origem. É a única concessão feita agora à sincronização futura: enviar linhas que o outro lado não tem passa a ser possível sem mudar o esquema.

[proposta] Anexos ficam em uma pasta ao lado do banco, nomeados pelo hash do conteúdo. O banco guarda só a referência.

[proposta] Busca por texto usa o FTS5 do SQLite sobre afirmações e mensagens.

### Caminho de uma nota

1. O usuário envia a mensagem. Ela é gravada na hora, com estado "aguardando", e aparece no chat.
2. Em segundo plano, o app junta as afirmações vigentes candidatas: as que compartilham entidades marcadas na mensagem e as mais próximas pela busca por texto, com um teto de quantidade.
3. O app chama o CLI escolhido com: prompt padrão, prompt do projeto, as candidatas, a mensagem e a data de hoje com o dia da semana.
4. A resposta, em JSON, é validada: tipos conhecidos, alvos das relações existentes entre as candidatas.
5. Afirmações e relações são gravadas em uma única transação.
6. O chat mostra, abaixo da mensagem, o que foi feito, com desfazer:

```
você  14:02  mudamos pra sqlite, postgres era exagero  #notas
────────────────────────────────────────────────────────────
✎ decisão · notas
  - Banco: Postgres
  + Banco: SQLite (Postgres era exagero)
  [ver no projeto]  [desfazer]
```

Se o CLI falhar, não houver rede ou a resposta for inválida, a mensagem continua guardada, marcada como "não estruturada", com nova tentativa automática e manual.

### Quando o modelo pergunta

[proposta] A resposta do modelo tem um campo de pergunta, vazio na grande maioria dos casos. Quando vem preenchido, a pergunta aparece no chat sem bloquear nada: as afirmações que não dependem dela já são gravadas, e a que depende fica pendente até a resposta.

[proposta] A resposta do usuário é ligada à pergunta de forma explícita (ele responde naquele cartão, não na próxima mensagem solta). Responder dispara uma segunda chamada com a mensagem original mais a resposta. Sem resposta, a afirmação continua visível como pendente e o usuário pode descartá-la.

### Apagar de verdade

[proposta] Existe um apagar definitivo de uma mensagem, para o caso de uma senha ou imagem privada colada por engano. Ele remove a mensagem, as afirmações e relações que saíram dela, as entradas de busca e os anexos que nenhuma outra mensagem usa. É a única exceção à regra de nunca apagar, pede confirmação e não tem desfazer. Fica registrado apenas que algo foi apagado, quando e por quem, sem o conteúdo.

### O chat só escreve

[proposta] No 0→1 tudo que é digitado no chat é tratado como nota. Uma pergunta como "qual banco decidimos?" é guardada como dúvida; consultar é pela busca e pela tela do projeto. Responder perguntas a partir das afirmações é o primeiro dos planos seguintes.

### Onde roda

[proposta] O 0→1 é construído e testado em Linux, na máquina do dono do projeto. O código não assume Linux (caminhos, detecção de CLIs), mas empacotar e testar em macOS e Windows fica para depois.

### Ordem e alcance das relações

[proposta] As mensagens são estruturadas uma de cada vez, na ordem em que foram enviadas. Uma mensagem estruturada com atraso (por falha ou falta de rede) não pode substituir afirmações vindas de mensagens mais novas que ela.

[proposta] Substituir vale para a afirmação inteira, em todos os projetos a que ela pertence. Quando a afirmação nova cobre menos projetos que a antiga, o modelo é instruído a perguntar, e o cartão de resultado mostra todos os projetos afetados.

### Entidades

[decidido] Projetos podem vir do GitHub: o usuário escolhe quais repositórios importar, e cada um vira um projeto com suas issues e PRs visíveis.

[decidido] Projetos também podem ser criados à mão, sem repositório: uma pasta de notas com nome. Na interface a ação é uma só, "Novo projeto", e importar do GitHub é um dos caminhos dentro dela.

[proposta] Também dá para criar um projeto à mão, sem repositório, pela tela de projetos ou aceitando uma sugestão ao digitar um `#` que não existe. O modelo nunca cria projetos. Pessoas e assuntos podem ser criados pelo modelo.

[proposta] Uma mensagem sem marcação é atribuída pelo modelo a um projeto existente. Se nenhum servir, vai para uma "Caixa de entrada", de onde o usuário a move.

[proposta] Renomear e unir entidades (`#nota` e `#notas`) é feito por registros de fusão: a entidade antiga passa a apontar para a nova, sem apagar nada.

[proposta] O estado de issues e PRs vindo do GitHub é um cache que pode ser sobrescrito; não faz parte das tabelas que só recebem inserções.

### Provedores

[proposta] Os CLIs são chamados com ferramentas desligadas: o modelo só lê o texto que recebe e devolve JSON.

[proposta] Um adaptador por CLI, com o mesmo contrato: recebe texto, devolve texto, informa os modelos disponíveis e se aceita imagens. O 0→1 traz adaptadores para `claude`, `opencode` e `cursor-agent`, que são os que podem ser testados. `codex` e Antigravity entram depois.

[proposta] O app detecta os CLIs instalados na primeira abertura e pede ao usuário que escolha um provedor e um modelo.

### GitHub

[decidido] O acesso ao GitHub usa o `gh` quando ele está instalado e autenticado. Quando não está, o app oferece login pelo navegador: mostra um código, o usuário confirma no github.com, e o app passa a falar direto com a API do GitHub.

[proposta] São dois adaptadores da porta `CodeHost`, escolhidos na primeira abertura. O token do login pelo navegador fica no cofre de senhas do sistema, nunca no banco de notas. Esse login exige um app registrado no GitHub, que o dono do projeto precisa criar na conta dele; o identificador desse app vai embutido no binário.

[proposta] Sem `gh` e sem login, o app funciona normalmente, só que sem importar repositórios nem sugerir issues e PRs.

A integração só lê:

- O app lista os repositórios a que o usuário tem acesso (os dele e os das organizações) e ele marca quais importar. A lista pode ser revista depois.
- Um projeto pode ser ligado a um ou mais repositórios.
- A tela do projeto mostra as issues e os PRs abertos dos repositórios ligados, cada um com as afirmações que o citam.
- Ao digitar `#`, o app sugere projetos e as issues e PRs dos repositórios ligados.
- Issues e PRs citados viram entidades, com título e estado.
- Quando uma issue fecha ou um PR entra, as afirmações vigentes ligadas a ele ganham um aviso de "possivelmente vencida".

### Imagens

[proposta] A imagem é anexada à mensagem e às afirmações que saírem dela. Se o adaptador aceitar imagens, o modelo a recebe; se não, ela é guardada sem ser interpretada.

### Prompts

[decidido] Há um prompt padrão global. [proposta] Cada projeto pode ter um complemento próprio.

### Telas

A aparência e os estados de cada tela serão definidos com a skill craft depois da aprovação deste documento e antes do plano de implementação. O que cada tela precisa fazer:

- **Chat (inicial):** escrever, anexar, marcar com `#` e `@`, ver o resultado da estruturação, desfazer, responder perguntas do modelo.
- **Projetos:** criar, renomear, unir, ligar a repositórios; inclui a Caixa de entrada.
- **Projeto:** o estado atual, agrupado por tipo (decisões vigentes, tarefas abertas, dúvidas abertas, fatos, ideias), montado de forma fixa a partir das afirmações, sem chamada ao modelo.
- **Afirmação:** texto, mensagem de origem, autoria, e a cadeia do que ela substituiu e do que a substituiu.
- **Busca:** por texto e por entidade, incluindo afirmações já substituídas quando pedido.
- **Ajustes:** provedor, modelo, prompts, repositórios ligados.
- **Primeira abertura:** detecção dos CLIs e escolha inicial.

### Arquitetura do código

[decidido] Trocar entre salvar local e salvar remoto passa por uma interface simples. O projeto nasce com organização limpa, fácil de estender e de testar, e segura para modelos de IA editarem.

[proposta] O padrão é **portas e adaptadores** (arquitetura hexagonal) com **núcleo funcional**: as regras ficam em funções puras, e todo contato com o mundo externo passa por uma interface (porta) implementada à parte (adaptador).

Um workspace Cargo, com a direção das dependências imposta pelo compilador:

```
crates/
  core/           tipos, regras puras, portas (traits) e casos de uso. Sem I/O.
  store-sqlite/   adaptador da porta Store
  providers/      adaptadores da porta Structurer: claude, opencode, cursor-agent
  github/         adaptador da porta CodeHost, via gh
  ui/             app em Rune; fala só com os casos de uso do core
```

`core` não depende de nenhum outro crate do workspace. Os adaptadores dependem só de `core`. Só `ui` conhece todos, e é nele que as peças são ligadas.

Portas do 0→1:

| Porta | Para quê | Implementações no 0→1 | Depois |
|---|---|---|---|
| `Store` | gravar e ler mensagens, afirmações, entidades, relações | SQLite (em arquivo; em memória nos testes) | remota, para o cliente web |
| `Structurer` | texto e candidatas entram, afirmações saem | três CLIs e uma falsa para testes | codex, Antigravity, modelo local |
| `CodeHost` | issues, PRs e seus estados | `gh` e uma falsa | outros hosts |
| `Clock` | data e hora | sistema e uma fixa | |

Portas previstas, sem código no 0→1: `Sync`, `Transcriber`, `Embedder`.

Sobre local e remoto, duas trocas diferentes passam por portas diferentes:

- **No app desktop, a nuvem não substitui o banco local.** O SQLite continua sendo a fonte da verdade, senão o app deixa de funcionar offline. A nuvem entra pela porta `Sync`, que envia e recebe linhas. Ligar ou desligar a nuvem é ter ou não um adaptador de `Sync`.
- **No cliente web, a troca é na porta `Store`**, com um adaptador que fala com o servidor.

[proposta] As portas são assíncronas e falíveis desde o início, para que um adaptador de rede caiba sem alterar quem as chama.

Regras que tornam o código seguro de editar:

- **Regras puras no `core`:** calcular o estado atual, validar a resposta do modelo, escolher candidatas e montar a visão de um projeto são funções sem I/O, testadas sem dublês.
- **Estados inválidos não compilam:** identificadores com tipo próprio para cada coisa, enums para tipo de afirmação e de relação, sem strings soltas.
- **Um conjunto de testes de contrato por porta:** todo adaptador de `Store`, presente ou futuro, passa pelos mesmos testes.
- **Respostas reais de modelos gravadas como arquivos de teste,** incluindo as malformadas, para testar a leitura do JSON sem chamar modelo.
- **Interface conferida pelo modo headless do Rune.**
- **Portões automáticos:** `cargo fmt`, `clippy` sem avisos e testes, rodados antes de qualquer mudança ser aceita.
- **Um `AGENTS.md` na raiz** com as regras acima e onde cada tipo de mudança deve ser feita.

## Ordem do trabalho

[proposta]

1. Instalar Rust e fazer dois testes descartáveis antes de qualquer plano:
   - **Qualidade da estruturação:** rodar o prompt contra notas reais e medir os erros, em especial um `substitui` errado, que esconde uma decisão válida.
   - **Viabilidade do Rune:** campo de texto com acentos, colar imagem e o popup de `#`/`@`.
2. Definir as telas e seus estados com a skill craft.
3. Escrever o plano de implementação, com o núcleo sem interface primeiro.

Se o Rune não fizer algo que o chat precisa, a primeira saída é construir o componente no próprio app. Trocar de framework volta para o dono do projeto decidir.

## Planos seguintes

Em ordem proposta, cada um com seu próprio design:

0. **Chat que responde:** perguntas respondidas a partir das afirmações vigentes, com as fontes.
1. **Reuniões:** captura de áudio, transcrição e separação de vozes gerando afirmações com o falante como autor. As assinaturas de CLI não fazem transcrição; exige modelo local ou API à parte.
2. **Busca semântica:** embeddings locais (`fastembed`, modelo multilíngue) para achar candidatas sem marcação.
3. **Nuvem e cliente web:** sincronização pela Cloudflare (Workers em Rust, Durable Objects com SQLite), opcional, com o modo local sempre disponível.
4. **Exportação para agentes de código:** o estado atual de um projeto como arquivo de contexto.

## Deixado para quem implementa

- Esquema exato das tabelas e índices.
- Formato do prompt e do JSON de resposta, e o teto de candidatas.
- Como cada adaptador invoca seu CLI e lista modelos.
- Frequência de consulta ao GitHub.
- O `rev` do Rune a fixar.
