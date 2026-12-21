# DESIGN.md · ibid

> Se este arquivo e o código discordarem, o código vale até o dono do projeto decidir. Registre o conflito em Open questions.
>
> O que o produto faz está em `docs/superpowers/specs/2026-12-18-notas-design.md`. Este arquivo trata só de como ele parece e se comporta.

## Product

App desktop de notas de projeto para desenvolvedores, feito em Rune (Rust), Linux primeiro. Substitui o hábito de anotar tudo num chat do Slack, onde as notas "ficam perdidas e bagunçadas".

A tela mais usada é o chat. O trabalho dela: registrar uma nota com o mesmo atrito de mandar uma mensagem (abrir e digitar) e ver, logo abaixo, o que o modelo fez com ela, com desfazer.

## Audience and voice

Desenvolvedores que já usam GitHub, `gh` e agentes de código. Público técnico; termos como issue, PR e commit não são traduzidos.

Interface em pt-BR e inglês desde o início (i18n). Datas e horas seguem o idioma: 18/12 e 14h02 em pt-BR; Dec 18 e 14:02 em inglês (hora em 24 h nos dois idiomas).

Tom: direto e curto (assumed). O app nunca fala como assistente: sem saudações, sem primeira pessoa, sem exclamações.

## Mood

Words: calmo, silencioso, nítido, preciso.

Never like: chat de IA genérico (bolhas, avatar de robô, brilhos, gradiente roxo); dashboard SaaS (cartões com sombra, gráficos decorativos); Slack (canais, notificações, reações disputando atenção); wiki corporativa (árvore de páginas pesada, barras de formatação).

## Brand

Nada definido pelo dono do projeto; tudo abaixo é proposta.

- Nome: ibid. Do latim *ibidem*, "no mesmo lugar"; é o que se escreve ao citar de novo a mesma fonte. Regras do dono do projeto: base latina, com significado, quatro letras no máximo.
- Logo: `design/marca/ibid-simbolo.svg`. As quatro letras de "ibid" empilhadas no mesmo lugar formam φ, o símbolo da proporção áurea, com o pingo do i no topo. Medidas de Fibonacci numa tela de 89: haste 55, bojo 34, traço 5, pingo 8. Funciona em uma cor; a cor de destaque, quando usada, vai só no pingo. Regras do dono do projeto: proporção áurea / Fibonacci, e uma ideia que surpreende quando a pessoa entende.
- Opções guardadas para rever: `design/arquivo/logos-ibid-cinco-opcoes.html` (em especial 3 "Idem", 4 "O lugar em comum" e 5 "Atribuição").
- Cor: neutros para fundo e texto e uma única cor de destaque, azul-aço (OKLCH matiz 230, saturação 0,14): `#006d91` no tema claro, `#3ec7fe` no escuro. Valores em `design/guia/tokens.css`.
- Fontes: Atkinson Hyperlegible Next na interface e Atkinson Hyperlegible Mono em identificadores, diffs e código. Licença livre; vão embutidas no app.
- As fundações devem caber no esquema de tokens do `rune-kit` (`Kit`: Palette, Type, Radius, Motion, Metrics), que deriva um tema a partir de fundo, texto e destaque.

## References

- Linear — take: tudo pelo teclado (paleta de comandos, atalho visível ao lado de cada ação); velocidade percebida (sem telas de carregamento, transições curtas). avoid: cara de ferramenta de gestão (status, prioridades, responsáveis e filtros por toda parte); texto pequeno e cinza.

## Constraints

- Plataforma: janela desktop, Linux primeiro; não assumir Linux no desenho. Largura de referência 1280 px, utilizável a partir de 720 px (assumed).
- Temas: claro e escuro desde o início, seguindo o sistema por padrão; em Configurações › Aparência a pessoa pode fixar «Claro» ou «Escuro». Toda tela e todo estado existem nos dois.
- Idiomas: pt-BR e inglês. Nenhum rótulo pode depender do comprimento de um idioma; desenhar com o texto mais longo.
- Leitura: corpo de 15 px ou mais; texto secundário com contraste AA (4,5:1), nunca cinza claro (decorre do "evitar" do Linear).
- Acessibilidade: WCAG AA, foco visível, tudo alcançável pelo teclado (assumed quanto ao nível AA).
- Ícones: um único conjunto de contorno (assumed).
- Movimento: curto e funcional, respeitando "reduzir movimento" do sistema (assumed).
- A estruturação leva segundos e roda em segundo plano: a interface nunca bloqueia a escrita e precisa de estados para "aguardando", "estruturada", "falhou" e "pergunta pendente".

## Decisions log

- 2026-12-18 — Interface em pt-BR e inglês desde o início — pedido do dono do projeto: "já nascemos com suporte i18n".
- 2026-12-18 — Temas claro e escuro desde o início — escolha do dono do projeto.
- 2026-12-18 — Linear como única referência, levando teclado e velocidade, evitando cara de gestão e texto pequeno cinza — escolha do dono do projeto.
- 2026-12-18 — Sem ferramenta de design; telas desenhadas em HTML e depois traduzidas para `rune-kit` — Rune não tem ferramenta de design própria.

- 2026-12-18 — Nome do produto: Acta — escolha do dono do projeto, que pediu um nome de base latina, com significado.
- 2026-12-18 — Logo construído com proporção áurea / Fibonacci — regra do dono do projeto.
- 2026-12-18 — Rejeitados os três primeiros logos (substituição, nó e aresta, retângulo áureo) — o dono do projeto os achou "genéricos de app de tecnologia" e "abstratos demais". O logo deve ser um símbolo que se entende sozinho.
- 2026-12-18 — Nome "Acta" descartado — já existe o acta.ai, que grava e resume reuniões, a mesma categoria da nossa fase de reuniões.
- 2026-12-18 — Rejeitada a segunda rodada de logos (capital romana, náutilo, placa de inscrição) — "não é um criativo que surpreende". O logo precisa de uma segunda leitura que a pessoa descobre depois.
- 2026-12-18 — Nome do produto: ibid — escolha do dono do projeto entre nomes latinos de até quatro letras.
- 2026-12-18 — Logo: opção 1, "No mesmo lugar" (φ com pingo) — escolha do dono do projeto; é a única em que o significado do nome produz o desenho. As opções 3, 4 e 5 ficam guardadas a pedido dele.
- 2026-12-18 — Espaçamento em múltiplos de 8 (4, 8, 16, 24, 32, 48, 64; o 4 é o único meio-passo) — escolha do dono do projeto, no lugar da escala de Fibonacci proposta. O logo mantém a construção em Fibonacci.
- 2026-12-18 — Rejeitados ouro velho como cor de destaque, e Inter e JetBrains Mono como fontes — o dono do projeto não gostou da cor e acha as fontes "batidas e comuns demais em SaaS". Fontes e cor devem ter caráter próprio.
- 2026-12-18 — Fontes: Atkinson Hyperlegible Next e Mono — escolha do dono do projeto entre três pares; uma família só, desenhada para as letras não se confundirem.
- 2026-12-18 — Rejeitadas também vermelhão, azul-petróleo e "só tinta" como cor de destaque — o dono do projeto pediu mais opções.
- 2026-12-18 — Cor de destaque: azul-aço — escolha do dono do projeto, depois de pedir critérios definidos. Candidatas geradas em OKLCH e medidas em contraste (WCAG) e em distância às cores de estado com daltonismo simulado; só a família do azul passou. Script: `design/guia/medir-cores.py`.
- 2026-12-18 — Item selecionado em lista nunca leva barra colorida na lateral; é só o fundo translúcido — o dono do projeto achou a barra "horrível".
- 2026-12-18 — Fundações (cores, tipo, espaçamento, regras de interação) aprovadas pelo dono do projeto.
- 2026-12-18 — Chat é um fluxo único, não um por projeto; cartão de resultado aberto só na mensagem mais recente, compacto nas antigas — aprovado junto com a lista de estados.
- 2026-12-18 — Barra lateral em três zonas (opção A de três): busca no topo; Chat e notas sem projeto; projetos com a coluna "abertas"; estado do GitHub e Ajustes no rodapé — a versão anterior misturava tudo no mesmo nível. O número do projeto conta pendências abertas, não o total de notas.
- 2026-12-18 — (proposta, aguardando o dono) Rótulos "Notas sem projeto" no lugar de "Caixa de entrada" e "Atualizando issues e PRs" no lugar de "Consultando o GitHub" — ele perguntou o que os dois significavam.

- 2026-12-18 — A ação da barra lateral é "Novo projeto", não "Importar do GitHub": projetos também são criados à mão, sem repositório (pedido do dono do projeto).

- 2026-12-18 — O estado do rodapé é "Lendo issues e PRs do GitHub". "Atualizando issues e PRs" foi rejeitado: dá a entender que o app escreve nelas. Regra de texto: o verbo diz exatamente o que o app faz; para o GitHub, que o app só lê, usar "ler", nunca "atualizar", "sincronizar" ou "enviar".

- 2026-12-18 — Tela de chat: estados desenhados em design/telas/chat (01 padrão, 02 vazio, 03 banco não abre, 04 sem rede, 05 janela estreita, 06 inglês, 07 folha de estados). Abaixo de 960 px a barra lateral vira uma faixa com botão para abri-la (proposta). Hora das mensagens em 24 h nos dois idiomas, para caber na margem (proposta).
- 2026-12-18 — "Notas sem projeto" no lugar de "Caixa de entrada" — o dono do projeto não entendeu o nome antigo e seguiu com o novo.

- 2026-12-18 — Textos do chat reescritos em palavras do usuário, depois que o dono do projeto achou a folha de estados confusa (proposta, aguardando ele): números internos de nota (#812) saem da interface, porque colidem com #projeto e com #14 de issue, e a nota passa a ser citada pelo conteúdo ou pela data; "afirmação" vira "item"; "estruturar" vira "organizar"; a linha de resultado diz o que aconteceu com a mensagem ("Guardada como decisão em notas"). O documento de produto ainda usa "afirmação" e "estruturar" como termos internos.

- 2026-12-18 — Nada clicável no fluxo parece texto solto: o que age (Desfazer, Refazer, Tentar de novo, respostas) é botão com borda; o que leva a outro lugar ou expande (Ver a nota, Ver no projeto, Mostrar mais) é link sublinhado. Botão sem borda fica só onde tem ícone (Anexar, modelo) — o dono do projeto não reconheceu "Refazer", "Ver a nota" e "Mais 9 itens" como ações.

- 2026-12-18 — Página de componentes em design/guia/index.html: cada peça com a regra e a matriz de estados, em claro e escuro. Estados da tela de chat aprovados pelo dono do projeto.

- 2026-12-19 — Cor do texto de exemplo ("Escreva uma nota") fica como na guia, mesmo abaixo de 4,5:1 (3,11:1 no claro, 3,99:1 no escuro) — decisão do dono do projeto: «mantém do guia».
- 2026-12-19 — O verbo é "guardar": a nota que não foi gravada diz «Não guardada», não «Não salvo» (o board de ajustes usa "salvo") — um verbo só para a mesma coisa (decisão do controlador, a rever).
- 2026-12-19 — Ctrl Z: com algo escrito no campo (texto, histórico, imagem ou rascunho de resposta) desfaz a escrita; com o campo vazio e intocado, desfaz a mensagem mais nova, e Ctrl Shift Z a refaz; com menu, diálogo ou a barra lateral aberta, não faz nada nos cartões. O "Ctrl Z" do botão Desfazer só aparece quando a tecla vale para ele — a mesma tecla nunca apaga escrita e cartão ao mesmo tempo (decisão do controlador, a rever).
- 2026-12-19 — O botão "mais" (⋯) de cada mensagem fica sob a hora, na coluna de 48 — não ocupa a linha do texto; pouco visível e primeira parada do Tab ficam para o dono ver (decisão do controlador, a rever).
- 2026-12-19 — Pergunta descartada: a linha diz «Guardada sem itens · pergunta descartada», sem "Refazer" — diz o que ficou e não oferece o que não existe (decisão do controlador, a rever).
- 2026-12-19 — A faixa do topo diz a causa, cada uma com a sua frase: sem rede, Claude Code deslogado (com o comando para entrar), nenhum modelo configurado (com o comando), programa não encontrado, e "o modelo não respondeu" quando não se sabe por quê — uma frase falsa ("Sem rede" sem ser a rede) quebra a regra de dizer o que aconteceu (decisão do controlador, a rever).
- 2026-12-19 — O erro do GitHub sai inteiro, nunca cortado: o rótulo curto no rodapé da barra lateral ("O GitHub não respondeu", "1 de 2 repositórios lidos") e, embaixo, a primeira frase inteira (o repositório e o que fazer, com os comandos em mono e selecionáveis), quebrando a linha numa caixa de até um terço da barra que rola e recebe o Tab; abaixo dela, sempre à mostra, «e mais N repositórios». Todas as frases ficam na nota da lista de `#`, com teto de três linhas que rola (Page Up e Page Down no campo), e a lista guarda três linhas. "Tentar" só quando tentar de novo pode dar certo. Na janela estreita com a barra fechada, o botão dela leva o ícone de aviso e diz «Abrir a barra lateral: issues e PRs não lidos» (decisão do controlador, a rever).
- 2026-12-19 — Rede caída sem o programa do modelo perceber: duas notas seguidas que demoram demais (90 s cada), sem resposta entre elas, começam a mesma queda de "o modelo não respondeu" — notas «Na fila · sem resposta desde …», uma sondagem a 1, 2, 5 e 15 minutos, «Tentar agora», e tudo organizado sozinho quando ele voltar a responder. Uma demora só continua sendo da nota («Não organizada», «Tentar de novo»); o limite de 90 s não muda (decisão do controlador, a rever).
- 2026-12-19 — «Ainda organizando» depois de 10 s, e não 5 s como estava no board 07 — o plano e a proposta 08 dizem 10 s (decisão do controlador, a rever).
- 2026-12-19 — "Cancelar" é botão com borda, não link: é uma ação (mudança do designer no board 07, mantida; decisão do controlador, a rever).
- 2026-12-19 — "Responder com texto" é link, não botão: abre o campo no lugar das opções (mudança do designer nos boards 01 e 06, mantida; decisão do controlador, a rever).
- 2026-12-19 — Janela estreita (abaixo de 960 px): a barra lateral vira a faixa de 48 com o botão que a abre por cima do chat, com véu; o foco entra nela (em Chat), o Tab fica dentro, e Esc, um clique fora, o botão ao lado do nome ou escolher Chat a fecham, com o foco de volta no botão; alargar a janela também fecha. A busca da faixa não aparece até existir. Janela mínima de 720×480 (decisão do controlador, a rever; board 10 é proposta).
- 2026-12-19 — Os controles da barra lateral que ainda não têm tela (busca, «Novo projeto», «Ajustes») não aparecem: um controle que não faz nada não é desenhado. Voltam com os planos que fazem as telas deles; os boards do plano 3 os mostram, a janela não (decisão do controlador, a rever).
- 2026-12-19 — Só a nota organizada mais nova abre o cartão inteiro; as anteriores mostram a linha compacta com «abrir» (decisão do controlador, a rever).
- 2026-12-19 — A etiqueta «Issue 14 foi fechada: 2 notas possivelmente vencidas» fica numa linha própria da nota, não junto de outra linha (decisão do controlador, a rever).
- 2026-12-19 — Um projeto com espaço se marca com aspas, `#"água viva"`; na nota enviada a marca aparece sem as aspas. Por isso nomes de projeto e de pessoa não podem ter `"` nem quebra de linha (decisão do controlador, a rever).
- 2026-12-19 — A linha «A imagem ficou guardada; o modelo não a leu.» só aparece na sessão em que a nota foi organizada; reabrindo a janela, ela não volta (decisão do controlador, a rever).
- 2026-12-19 — Hora em 24 h também em inglês (14:02), como nos boards 01 e 06 (decisão do controlador, a rever).
- 2026-12-19 — O rodapé do GitHub mostra até três linhas inteiras da frase (menos, se um terço da barra não couber três), nunca uma linha cortada ao meio; passando disso, a caixa rola, a borda esmaece onde há mais, e só então entra no Tab, com anel de foco, o papel de região e o nome «Por que issues e PRs não foram lidos». A nota da lista de `#` esmaece do mesmo jeito, e Page Up e Page Down só vão para ela quando ela rola (decisão do controlador, a rever).
- 2026-12-19 — Plano 4 (telas): as 18 decisões abaixo foram construídas a partir das propostas dos boards, lendo cada uma do jeito mais barato e verdadeiro diante do código; todas aguardam a revisão do dono (lista completa, com o custo de mudar, em `docs/superpowers/plans/2026-12-20-ibid-telas.md`, «Decisions made in this plan»).
- 2026-12-19 — «Concluir» à mão é uma relação «conclui» do item com ele mesmo (proposta construída, aguarda o dono).
- 2026-12-19 — «Desfazer a troca» tira só a troca: o item anterior volta a valer e o novo continua valendo; numa troca que foi mover, a cópia movida sai também (proposta construída, aguarda o dono).
- 2026-12-19 — Item pendente não tem ações no painel, só «Responder no chat»; o board mostra Mover e Desfazer (proposta construída, aguarda o dono).
- 2026-12-19 — O estado «nota de origem apagada para sempre» não existe: apagar para sempre leva os itens junto (proposta construída, aguarda o dono).
- 2026-12-19 — «abrir» na linha compacta continua abrindo o cartão; o painel do item abre pela linha do item (proposta construída, aguarda o dono).
- 2026-12-19 — `Ctrl Z` tem um sentido só; o «Desfazer» de 8 s depois de mover é botão sem tecla, e depois de concluir também aceita `Ctrl Z` (proposta construída, aguarda o dono).
- 2026-12-19 — Só o Claude Code pode ser escolhido; opencode e cursor-agent aparecem como instalados ou não, com o motivo. Sem chamada de teste ao escolher: a primeira nota é o teste (proposta construída, aguarda o dono).
- 2026-12-19 — Sem comandos de instalação na tela: a frase diz o nome do programa (substituída: o bloco de comando com «Copiar» mostra o comando que o dono precisa rodar).
- 2026-12-19 — Linhas de repositório mostram só o nome (e «já é um projeto»): sem privado/arquivado/idade, sem conta, sem versão do gh (proposta construída, aguarda o dono).
- 2026-12-19 — Ajustes › Dados mostra o arquivo e o tamanho, sem contagem de notas e imagens (proposta construída, aguarda o dono).
- 2026-12-19 — Orientações: «Restaurar o padrão» põe o texto padrão no campo e não guarda; o verbo é «guardar»; «Guardado hoje às …» só aparece depois de guardar nesta sessão (proposta construída, aguarda o dono).
- 2026-12-19 — Cabeçalho do projeto diz «Criado em 02/12» e os repositórios ligados; «Criado a partir de 2 repositórios» não fica gravado em lugar nenhum (proposta construída, aguarda o dono).
- 2026-12-19 — Nota cancelada diz «você cancelou», sem a hora do board (proposta construída, aguarda o dono).
- 2026-12-19 — Problemas do GitHub ficam no rodapé da barra lateral; a faixa «O acesso ao GitHub venceu» e «Entrar de novo» pertencem ao login pelo navegador, que não foi construído (proposta construída, aguarda o dono).
- 2026-12-19 — Busca: recentes só desta sessão; até 50 itens dos 200 mais novos, com «mais de 200 resultados» além disso; a dica de «nada achado» não calcula uma palavra mais curta (proposta construída, aguarda o dono).
- 2026-12-19 — Teclado: `Esc` sem nada aberto põe o cursor no campo de escrever; o fluxo é uma parada de Tab e ↑ ↓ andam nas mensagens (proposta construída, aguarda o dono).
- 2026-12-19 — Um campo de escrever para a janela inteira: o texto escrito no chat continua lá numa página de projeto (proposta construída, aguarda o dono).
- 2026-12-19 — Seções com muitas linhas abrem de 50 em 50 (proposta construída, aguarda o dono).
- 2026-12-19 — Ajustes na direção B, «Seções ao lado»: lista de 192 px com ícones (Modelo, Orientações, GitHub, Dados) ao lado do corpo de 560 px que mostra só a seção escolhida; abaixo de 960 px a lista vira abas no topo; a linha do GitHub leva o ícone de atenção quando algo não foi lido — escolha do dono do projeto, que rejeitou a página empilhada.
- 2026-12-19 — Em Ajustes › Modelo, o modelo é um seletor de três posições (haiku, sonnet, opus), que aplica na hora; o menu de modelo do campo de escrever continua sendo menu, na mesma ordem — construído a partir do board B.
- 2026-12-19 — Ícone de projeto: livro para projeto com repositório do GitHub ligado agora, pasta para projeto sem repositório; o tipo segue as ligações e não é gravado — pedido do dono do projeto.
- 2026-12-19 — Cor do ícone de projeto: um conjunto fechado de 8 cores (âmbar, oliva, musgo, verde, turquesa, anil, violeta, ameixa) mais «Padrão», na mesma claridade nos dois temas; a cor é só o traço do ícone de 16 px, nunca o nome, uma barra ou um fundo; cada escolha é uma linha gravada (só INSERT); ao unir projetos, o que fica guarda a sua própria cor — pedido do dono, paleta construída pelo design.
- 2026-12-19 — A cor se troca pelo botão do ícone no cabeçalho do projeto ou, na barra lateral, com Shift F10 (ou a tecla Menu) na linha do projeto; o clique com o botão direito também abre a cor (decisão do controlador, a rever).
- 2026-12-19 — Programas de modelo aparecem com a marca oficial de cada um, num espaço fixo — pedido do dono do projeto.
- 2026-12-19 — Bloco de comando com cara de terminal (fonte mono, fundo de código, «Copiar»); no escuro o fundo é #000, contraste 1,18:1 com a página, o limite para continuar mais escuro que ela (decisão do controlador, a rever).
- 2026-12-19 — Código, comentários e mensagens de commit em inglês; português só nos textos da interface, da linha de comando, nos dados de teste e nos documentos para o dono — ordem do dono do projeto.
- 2026-12-19 — Uma janela por arquivo de notas: a segunda diz «O ibid já está aberto em outra janela. Feche esta e use a que já está aberta.» e só oferece «Fechar»; a linha de comando continua funcionando ao lado. A alternativa, trazer a primeira para a frente, o Rune não oferece hoje (proposta construída, aguarda o dono).
- 2026-12-19 — Frases do GitHub na linha de comando sem primeira pessoa («acme/site ligado ao projeto…», «4 issues e 2 PRs lidos de acme/site.», «acme/site não foi lido: …») — regra do dono; as outras frases da linha de comando em primeira pessoa («não consegui organizar») continuam, aprovadas no plano 1.
- 2026-12-19 — Editar o texto de um item organizado («Editar» no painel) grava um item novo, da pessoa, que substitui o anterior, como mover de projeto; a nota digitada nunca muda, e «Desfazer a edição» traz o texto anterior — pedido do dono («precisamos poder editar a nota»), com a regra que a spec já tinha («editar à mão é criar uma afirmação nova que substitui a anterior»).
- 2026-12-20 — Abrir um item «Ao lado» (o padrão, o painel) ou «Em página» é uma escolha em Ajustes › Aparência; o painel ganha «Abrir em página» (só desta vez) e a página, «Mostrar ao lado». Em página, o item ocupa a coluna do conteúdo no lugar da página de origem, que fica montada e escondida para voltar como estava; o campo de escrever continua embaixo, como na página de origem (os Ajustes, que não têm campo, continuam sem) — pedido do dono.
- 2026-12-19 — «Notas sem projeto» e «Notes without a project» são nomes reservados: nenhum projeto pode ter esses nomes, como já não podia ter «inbox» (decisão do controlador, a rever).
- 2026-12-20 — Lixeira: o que era «Desfazer» permanente virou «Excluir» (nota pelo «…» do card, item pelo painel), «Refazer» virou «Restaurar», e a nova página «Excluídos» (linha fixa na barra lateral, embaixo dos projetos, com a lixeira; o número só quando > 0) lista notas e itens excluídos com «Restaurar»; «Apagar definitivamente» só na nota inteira, porque o core apaga mensagens. O «Desfazer» de 8 s logo depois de uma ação continua — pedido do dono («desfazer seria excluir?»).
- 2026-12-20 — Painel e página do item: as ações sobem para uma linha logo abaixo do texto, botões pequenos com borda, ícone e nome («Concluir», «Editar», «Mover de projeto» e, depois de um espaço, «Excluir» quieto, na cor do texto); se não couberem numa linha, perdem o nome do fim para o começo e ficam só com ícone e dica. Somem os botões permanentes «Desfazer o movimento» e «Desfazer a edição»: depois de concluir, mover, editar ou excluir, uma faixa de 8 s no pé diz o que aconteceu, com «Desfazer» e Ctrl Z. O estado é uma etiqueta com uma frase de dica; «Voltar» tem a seta — pedido do dono («esses CTAs estão horríveis»).
- 2026-12-20 — Clicar no texto do item abre «Editar» (cursor de texto e borda leve ao passar o mouse, sem mexer nada; Enter também), menos em item substituído, pendente ou excluído; o cursor vai para o fim, porque o Rune não informa o ponto do clique. O item em página, com 880 ou mais de conteúdo, tem duas colunas: texto grande, ações e «De onde veio» à esquerda; Estado, Projeto, Tipo, Criada e Histórico numa coluna de 264 à direita, rolando juntos; abaixo de 880 e no painel, uma coluna só — pedido do dono («clicar na nota deve permitir editar ela», «mal diagramada demais»).
- 2026-12-20 — A miniatura de uma imagem enviada abre a imagem inteira dentro do app, por cima da janela (nome «Abrir a imagem 2 de 3»); a barra de cima tem «2 de 3», anterior, próxima e «Fechar»; ← → andam pelas imagens da nota e voltam ao começo no fim; Esc, o clique fora e «Fechar» fecham e o foco volta à miniatura; a imagem nunca passa do tamanho que tem (sem zoom, sem arrastar, sem salvar) — pedido do dono do projeto.
- 2026-12-19 — A coluna de números da barra lateral perdeu o título «abertas»; cada número diz o que conta na dica e para o leitor de tela: «3 tarefas ou dúvidas abertas» (é o que o número conta: tarefas e dúvidas em vigor) — pedido do dono do projeto.
- 2026-12-19 — A barra lateral se recolhe na janela larga: botão ao lado da marca «ibid» (ícone de painel, «Recolher a barra lateral») ou `Ctrl B`; recolhida, a janela larga fica igual à estreita, e o botão da faixa de cima traz a barra de volta para o lugar («Mostrar a barra lateral»); abaixo de 960 px o `Ctrl B` abre e fecha a barra por cima; a escolha fica guardada — pedido do dono do projeto (board chat/12).
- 2026-12-19 — Cada grupo da página do projeto (os cinco tipos de item e «Issues e PRs abertos») recolhe pelo título: seta à esquerda (a mesma seta para baixo, virada para o título quando recolhido), título e contagem num botão; os links do fim continuam fora dele; ↑ ↓ passam pelos títulos, ← fecha e → abre; a escolha vale por tipo, para todos os projetos, e fica guardada; abrir um item pela busca abre o grupo só naquela página — pedido do dono do projeto (board projeto/04).
- 2026-12-20 — A coluna do conteúdo (chat, página do projeto, item em página) tem a largura da pessoa: cada borda é uma alça de 8 px logo fora da coluna, com um tracejado de 1 px na cor `--divider` que só aparece com o ponteiro perto, com o foco do teclado ou arrastando; arrastar muda a largura dos dois lados (a coluna continua no meio), entre 608 (a barra do campo de escrever ainda cabe numa linha) e o que cabe ao lado da barra lateral e do painel; dois cliques voltam aos 640; uma parada de Tab, na borda direita (← → de 16 em 16, Home volta ao padrão); a largura fica guardada quando o arrasto termina; Ajustes › Aparência tem «Restaurar o padrão»; Ajustes não muda — pedido do dono do projeto («um tracejado bem leve para mostrar a max-width do grid e deixar o user redimensionar»).
- 2026-12-20 — «Procurar de novo» (Ajustes › Modelo) gira o próprio ícone, no mesmo quadrado de 28, por pelo menos 600 ms depois de apertado, mesmo com resposta imediata; apertar procura de verdade, sem reaproveitar a resposta dos últimos 60 s (a reaproveitada fica só para as buscas automáticas) — pedido do dono do projeto.
- 2026-12-20 — Rótulos revistos e aprovados pelo dono («ok! válidos!»): «salvar» no lugar de «guardar» (substitui a linha de 19/12); «ativo/inativo» no lugar de «valendo»; «vincular/desvincular» no lugar de «ligar»; «Configurações» no lugar de «Ajustes»; «Instruções» no lugar de «Orientações»; «Concluir» fica; «Reativar», «Reabrir», «Excluir itens»; «Verificar de novo» nos três lugares; «pode estar desatualizado»; «nota» no lugar de «mensagem»; «Atualizar» (ícone) e «atualizado há…» só na lista da página do projeto, e «Atualizar» nunca com issues, PRs ou repositório como objeto. Os boards em HTML ainda mostram as palavras antigas.

- 2026-12-20 — Cabeçalho da página do projeto, opção A (board `projeto/05-cabecalho`): o título fica (20 px, quebra); «⋯» ao lado abre Renomear (`F2`), Trocar a cor, Vincular repositório, Excluir projeto… e, no pé, «Criado em». Cada repositório vinculado é uma etiqueta com a marca do GitHub, `dono/` apagado e o nome, que abre Abrir no GitHub, Copiar o link e Desvincular deste projeto («Nada muda no GitHub.»); desvincular vale na hora. Uma linha só de situação: itens · issues e PRs abertos · atualizado há · Atualizar, e «Por tipo | Por data» no fim. Sem repositório, «Vincular repositório do GitHub» com borda. «Notas sem projeto» não tem «⋯» — pedido do dono.
- 2026-12-20 — Renomear um projeto: o título vira um campo do mesmo tamanho, com o nome selecionado e uma nota embaixo («Muda o nome no ibid. Os repositórios continuam com o nome que têm no GitHub.»); Enter salva, Esc cancela; as recusas aparecem no mesmo lugar. O nome antigo fica livre — pedido do dono.
- 2026-12-20 — Excluir um projeto segue a lixeira: diálogo com o foco em «Cancelar», o projeto e os itens dele vão juntos para «Excluídos» (uma linha com «Restaurar»); a janela vai para o Chat com a faixa de 8 s «Desfazer» (Ctrl Z). Se o nome foi tomado enquanto isso, a linha diz e oferece outro nome. Sem apagar de vez — pedido do dono.
- 2026-12-20 — Cor livre do ícone, opção A: «Outra cor…» é a última amostra e abre embaixo, na mesma largura (376), área de saturação e claridade, faixa de matiz, «Hex» com «Aplicar» com borda, e o ícone no tema escuro e no claro; a cor vale exatamente como escolhida, sem ajuste; a última cor livre vira a 10ª amostra. Na janela com menos de 640 de altura a área encolhe para caber — pedido do dono («deixe ser um color picker, user escolhe»).
- 2026-12-20 — «Por data» na página do projeto: os itens do mais novo para o mais antigo, sob «Hoje», «Ontem», «18/12», cada linha começando pelo tipo numa etiqueta; o que não vale mais fica atrás de «N inativos», fechado; issues e PRs continuam embaixo. A escolha vale para todos os projetos e fica guardada — pedido do dono («ver sem agrupar… a do topo sendo a mais recente»).
- 2026-12-20 — Ler menos do GitHub: a primeira leitura de um repositório traz as 300 issues e PRs abertos atualizados mais recentemente, e as seguintes só o que mudou desde a última; uma issue citada numa nota que ainda não foi lida é lida sozinha antes de a nota ir para o modelo. O modelo recebe as citadas e até 12 abertas cujo título tem palavras da nota (as raras pesam mais), no lugar das 40 mais recentes. Quando a lista foi cortada, a seção «Issues e PRs abertos» diz numa linha quieta «Mostrando os 300 mais recentes de N abertos» (sem o número, se o GitHub não o deu; com o repositório no fim, se o projeto tem mais de um) — pedido do dono («lemos todas as issues e PRs do projeto? pode ser meio demais»; «ok!»).
- 2026-12-20 — Excluir projeto, depois das revisões: um item que também está em outro projeto ativo fica nele, e o diálogo diz quantos («1 item também está em outro projeto e continua lá.»); quando todos os projetos de um item são excluídos, ele vai com o último. Restaurar com o nome próprio tomado oferece outro nome («Renomear e restaurar»); com o nome de um projeto juntado a ele tomado, a linha diz para renomear ou excluir o outro projeto, sem campo. Duas exclusões seguidas: «Desfazer» desfaz a última e a faixa da anterior volta com o tempo que lhe resta. Um projeto novo que toma o nome de um excluído é outro projeto: os itens do excluído não ficam nele, e mover um item para ele leva o item para ele. Aberto pela barra lateral, o diálogo só conta e só confirma quando a página do projeto chegou — achados das revisões.
- 2026-12-20 — Sob o item em página, o campo de escrever tem as bordas do bloco de duas colunas (começa no texto, acaba no fim da coluna da direita) e as alças de largura somem ali — pedido do dono («não pode existir esse bug após a nova UI»).

- 2026-12-20 — Barra de rolagem com datas no chat (board `chat/13`, proposta aprovada `propostas/barra-de-datas`): a barra à direita representa o histórico inteiro, contado em notas; parada, indicador de 4 em `border-hover`; com o ponteiro, faixa em `tint-hover`, indicador de 8 em `text-muted` e marcas de mês na margem à direita da coluna (no máximo 8, ano onde muda, «hoje» embaixo, só anos quando são muitos; nenhuma sem 96 de margem, ou seja, abaixo de 960); arrastando, um balão com o dia e quantas notas ele tem; o chat só lê e pula ao soltar, para o começo daquele dia, e o leitor de tela ouve «Notas de …». Não é parada do Tab. As páginas longas (projeto, Excluídos, Configurações) e a lista da busca ganham a mesma barra sem marcas, desenhada pelo kit do Rune (`rune-kit-core`). Sem animação: tudo muda na hora, então «reduzir movimento» não tem o que tirar — pedido do dono («seria interessante ter»).
- 2026-12-21 — Tema escolhido em Configurações › Aparência: «Sistema» (padrão), «Claro» ou «Escuro», no mesmo seletor de «Abrir itens»; vale na hora e é gravado (só INSERT) — pedido do dono.
- 2026-12-21 — Etiqueta do tipo do item com ícone de 12 px antes do nome (Decisão bandeira, Tarefa caixa, Dúvida interrogação, Fato documento, Ideia lâmpada), no cinza da etiqueta neutra; sem cor por tipo, porque a cor das etiquetas diz estado e as 8 cores de projeto são só do ícone — pedido do dono («seria bom ter cor nas tags»), resolvido com ícone por escolha dele.

## Open questions

- O logo é um rascunho de direção; falta o desenho final (peso do traço, posição do pingo, versão para ícone de app).

- Tom direto e curto, sem voz de assistente. (assumed)
- Só uma referência foi dada; o mínimo recomendado são duas.
- A conferir pelo dono na janela de verdade (`docs/conferir-na-janela.md`): acentos com tecla morta e IME no Wayland, imagem colada, arrastar e soltar, o seletor de «Anexar» e a janela acordar sozinha quando chega a resposta do modelo — o Rune passou nos testes sem janela, mas isso só a janela real mostra.
- Para o dono decidir: as frases novas da faixa e do GitHub (causa desconhecida, programa não encontrado, sem `gh`, sem repositório ligado); «Ainda organizando» em 10 s; "Cancelar" como botão; aspas "x" ou «x»; o botão de fechar ao lado do nome na barra lateral aberta e o véu claro fraco (board 10); "Desfazer" por 8 s depois de mover um item; o contraste fraco do ⋯; se o `agy` entra como provedor com ferramentas só bloqueadas (sandbox, sem aprovação automática) em vez de desligadas.
- «nota» ou «mensagem»: a janela usa os dois para a mesma coisa (o diálogo de apagar diz «mensagem»; o resto, «nota»).
- «Tentar» do rodapé do GitHub e «Descartar» da pergunta são links, como nos boards; as outras ações de tentar de novo viraram botão. Ficam links ou viram botão?
- Textos de 11 e 12 px (etiquetas, dicas, rodapé): pequenos para a regra de evitar texto pequeno cinza.
- Os valores de 2 px do guia (espaço entre as linhas da barra lateral, respiro do diff) fogem da escala de 8.
- O cartão desfeito a 50 % de opacidade: contraste 3,27:1 no claro, e 2,19:1 no diff desfeito.
- O ⋯ de cada mensagem sempre à mostra, ou só com o mouse em cima ou com foco.
- Maiúscula nos links: «abrir» e «ver a nova» começam com minúscula; «Ver a nota» e «Mostrar tudo», com maiúscula.
- Diferenças do board 07 que ninguém decidiu: a etiqueta de vencida numa linha própria; «Mostrar tudo» numa linha própria; texto cortado em três linhas sem esmaecer; a dica de teclas fica com o campo em várias linhas; mensagens antigas mostram a hora e não a data; a lista de `@` sem os identificadores das pessoas.
- Fechadas pelo plano 4: a tela de Ajustes (direção B), o ícone e a cor de projeto, a busca, o painel do item, mover item, «Novo projeto» e uma janela por arquivo.
- Abertas pelo plano 4, para o dono: as cores âmbar, oliva, musgo e verde ficam perto do vermelho de perigo para quem tem daltonismo; o fundo #000 do bloco de comando no escuro (1,18:1); dobrar acentos nos nomes de projeto («ação» e «acao» hoje são dois projetos); recusar a segunda janela em vez de trazer a primeira para a frente; a lista completa em `docs/conferir-na-janela.md`, «Decisões que são suas».
- Decidida pelo dono em 20/12: clicar numa issue ou PR (ou Enter na linha) abre um menu sobre a linha, na mesma peça do menu ⋯ da nota: «Citar numa nota» (padrão; escreve a mesma marca da lista do `#` no campo, na posição do cursor), «Abrir no GitHub», «Copiar o link» e, quando há itens que a citam, «Ver os itens que citam» (o que o Enter fazia antes). Só leitura: nada é escrito no GitHub. A linha agora se anuncia como «Issue 41, título, aberta». Ctrl Enter segue abrindo no navegador.
