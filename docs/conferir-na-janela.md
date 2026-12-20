# Conferir na janela

O que os testes sem janela não mostram. Uma linha por coisa a tentar, agrupada por tela. Leva uns 40 minutos.

> A janela de verdade chama o `claude` e o `gh` de verdade. Organizar uma nota é uma chamada real ao modelo, na sua assinatura. O ibid só lê o GitHub.

## Antes de começar

Abra o ibid com um banco descartável, para não tocar nas suas notas:

```
mkdir -p /tmp/ibid-conferir && IBID_DB=/tmp/ibid-conferir/notas.db cargo run -p ibid-ui
```

Todo comando deste roteiro leva o mesmo `IBID_DB=/tmp/ibid-conferir/notas.db`: sem ele, o comando grava nas suas notas de verdade. Para recomeçar do zero, apague `/tmp/ibid-conferir`.

Na primeira abertura, sem modelo escolhido, a janela procura os programas instalados e escolhe o Claude Code sozinha se ele for o único que serve; se não, Configurações › Modelo mostra o que falta.

## Chat e campo de escrever

- Digite `ação, não, é, ç` com teclas mortas, no campo e em «Escrever resposta»: as letras saem acentuadas, sem `~a` solto nem letra repetida.
- Cole um print com Ctrl V: a miniatura aparece no campo; ao enviar, a nota mostra a imagem.
- Clique na miniatura de uma imagem enviada (ou Tab até ela e Enter ou Espaço): a imagem abre inteira por cima da janela, com «Fechar» no alto à direita. Com mais de uma imagem na nota, aparecem «2 de 3» e as setas «Imagem anterior» e «Próxima imagem»; ← → andam pelas imagens e, na última, voltam à primeira. Esc, um clique fora da imagem ou «Fechar» fecham, e o foco volta à miniatura. Reduza a janela a 720 × 480: a imagem encolhe para caber e nunca fica maior que ela mesma. Com o painel de um item aberto, abra a imagem: o painel fica como estava, e o primeiro Esc fecha só a imagem.
- Arraste um PNG e depois um PDF para a janela: o campo diz «Solte para anexar à nota»; o PNG entra; o PDF fica de fora com «Não anexado» e o motivo.
- Clique em «Anexar»: abre o seletor do sistema; Cancelar no seletor não muda nada.
- Envie uma nota e não mexa em nada: «Organizando» vira o resultado sozinho.
- Na primeira abertura, o cartão «Primeiro uso» no alto do chat diz qual programa foi escolhido, com «Trocar modelo»; sem programa instalado, mostra «Verificar de novo» e «Abrir configurações». Ele só aparece na sessão em que a escolha foi feita.
- No rodapé do campo, o botão com o nome do modelo abre o menu: os modelos do programa, «atual» no que está em uso, e «Abrir configurações». Sem programa, o botão diz «Escolher modelo» e o menu só leva às configurações.
- Ctrl Z com texto no campo desfaz a escrita, nunca uma nota; com o campo vazio e intocado, desfaz a nota organizada mais nova; Ctrl Shift Z refaz.
- Envie uma nota e feche a janela logo em seguida: se ainda estiver salvando, o campo avisa e a janela fecha sozinha depois; ao reabrir, a nota está lá.
- Selecione com o mouse o comando de uma faixa (ou do rodapé do GitHub), copie e cole num terminal: sai só o comando, sem crases nem espaços.

## Cancelar (só para o controlador, com modelo de verdade)

- Envie uma nota longa e aperte «Cancelar» enquanto organiza: a nota fica «Não organizada · você cancelou», com «Organizar»; nenhum processo `claude` fica rodando (`pgrep -a claude`).
- Cancele e feche a janela logo em seguida: confira com `pgrep -a claude` o que ficou para trás (veja «Decisões que são suas»).

## Barra lateral

- Estreite a janela para menos de 960 px, passando várias vezes pelos 960: a barra vira a faixa de cima, nada pisca, e a janela não fica menor que 720×480.
- Na janela estreita, abra a barra e escolha um projeto: a barra fecha sozinha e a página do projeto aparece.
- Na janela estreita, abra a barra e aperte Esc, ou clique fora: ela fecha e o foco volta ao botão que a abriu.
- Na janela larga, clique no botão ao lado da marca «ibid»: a barra lateral recolhe, a janela fica igual à estreita e o foco vai para o botão da faixa de cima. Clique nele: a barra volta para o lugar (não por cima).
- Aperte Ctrl B na janela larga: a barra recolhe e volta. Abaixo de 960 px, Ctrl B abre e fecha a barra por cima. Com a busca (Ctrl K) aberta, Ctrl B não faz nada.
- Recolha a barra, feche o ibid e abra de novo: ela continua recolhida.
- Com a barra recolhida e uma leitura do GitHub que falhou, o botão da faixa leva o ícone de atenção; ao mostrar a barra, o rodapé diz o que aconteceu.
- Com o foco numa linha de projeto, aperte Shift F10 (ou a tecla Menu): abre a escolha de cor; Esc fecha e o foco volta para a linha.
- Clique com o botão direito numa linha de projeto: abre a mesma escolha de cor.
- Vincule e desvincule um repositório de um projeto: o ícone troca entre livro e pasta na hora.
- Pare o mouse sobre o número à direita de um projeto (e de «Notas sem projeto»): a dica diz o que ele conta, por exemplo «3 tarefas ou dúvidas abertas»; acima da lista não há mais o «abertas».
- Deixe o ibid aberto por umas horas: «Hoje» e «Ontem» trocam na virada do dia; o rodapé lê o GitHub de novo a cada 15 minutos.
- Num projeto vinculado a um repositório com mais de 300 issues e PRs abertos: no fim de «Issues e PRs abertos» aparece «Mostrando os 300 mais recentes de N abertos», com N igual ao número de abertos que o GitHub mostra no repositório.
- Escreva uma nota que cita uma issue que não está na lista (`dono/repo#N` de uma issue antiga ou fechada): a issue é lida primeiro (uma leitura só dela) e a nota é organizada já citando a issue.

## Página do projeto

- Abra um projeto com mais de 300 itens e role até o fim com a roda e com Page Down: a rolagem não engasga, e as seções grandes abrem de 50 em 50.
- Clique num link de seção com o mouse e anote se aparece um anel de foco no link que entra no lugar (com o mouse não deveria aparecer).
- Clique no ícone ao lado do título: abre a escolha de cor; escolha uma; ela vale na barra lateral também.
- Escreva uma nota no campo da página: o resultado aparece acima do campo.
- Clique no título «Decisões» (ou na seta ao lado): o grupo recolhe, fica só o título com a contagem, e o que vem abaixo sobe. Clique de novo: ele volta.
- Com o grupo recolhido, clique em «3 substituídas» no fim do título: o grupo abre e mostra o que está inativo. Em «Issues e PRs abertos» recolhido, «Atualizar» (o ícone de setas) continua funcionando.
- Clique numa issue ou PR de «Issues e PRs abertos» (ou use ↑ ↓ e Enter): abre um menu sob a linha com «Citar numa nota», «Abrir no GitHub», «Copiar o link» e, se algum item cita aquela issue, «Ver os itens que citam». «Citar numa nota» põe a marca (`dono/repo#41`) no campo de escrever, onde está o cursor, com um espaço depois, e o texto que já estava lá fica. «Abrir no GitHub» abre o navegador; «Copiar o link» mostra «Copiado» por dois segundos. Esc fecha o menu e o foco volta para a linha. O mesmo menu vale para as que fecharam nesta semana. Nada é escrito no GitHub.
- Com o teclado: ↑ ↓ passam pelos títulos dos grupos e pulam os itens de um grupo recolhido; no título, Enter ou Espaço abrem e fecham, ← fecha e → abre.
- Recolha «Ideias» num projeto e abra outro: lá «Ideias» também está recolhido. Feche o ibid e abra de novo: continua recolhido.
- Com o leitor de tela (Orca), passe pelo título de um grupo: ele diz o nome, a contagem e se está recolhido ou expandido.

## Painel do item

- Abra um item e feche com Esc: o foco volta para a linha que o abriu.
- Com o painel aberto, ↑ ↓ na lista: o painel acompanha o item escolhido.
- As ações ficam logo abaixo do texto, numa linha só: «Concluir», «Editar», «Mover de projeto» e, no fim, «Excluir». No painel estreito, os últimos ficam só com o ícone; passe o mouse para ver o nome.
- «Concluir»: no pé do painel aparece a faixa «Concluída agora · Desfazer · some em 8 s». «Desfazer» ou Ctrl Z nesses 8 s: o item volta a «Aberta».
- Passe o mouse no estado (a etiqueta ao lado do tipo): uma frase diz o que ele quer dizer.
- «Excluir»: o leitor de tela diz «Item excluído», o texto fica riscado e a faixa «Item excluído · Desfazer» aparece por 8 s. Desfazer traz o item de volta; sem desfazer, ele vai para «Excluídos».
- Num item que cita um PR já mesclado: o histórico diz «lido do GitHub às …» com a hora da última leitura.

## Editar um item

- Num item ativo, clique no próprio texto (o cursor vira o de texto e aparece uma borda leve ao passar o mouse; nada se mexe), ou aperte «Editar», ou Tab até o texto e Enter: o texto vira um campo com o cursor no fim, e as outras ações somem. «Salvar» só acende quando o texto muda.
- Num item substituído, pendente ou excluído, clicar no texto não abre nada: dá para selecionar e copiar.
- Escreva um texto longo: o campo cresce até umas 8 linhas e depois rola por dentro; nada mais no painel muda de tamanho.
- Aperte Ctrl ↵: o painel mostra o texto novo, «Editada por você às …» embaixo dele e, no histórico, «Editada. Antes: «…»». No pé do painel, a faixa «Item editado · Desfazer» por 8 s; no card do chat, «Desfazer» no lugar de «Mover de projeto».
- Esc com o campo aberto fecha só a edição, sem salvar; o segundo Esc fecha o painel.
- «Desfazer» (na faixa ou no card): o texto anterior volta a ficar ativo, uma vez só na página do projeto e na busca. Depois dos 8 s não há botão permanente para desfazer a edição: edite de novo.

## Abrir um item em página

- Em Configurações › Aparência, escolha «Em página inteira» com as setas: a escolha vale na hora, sem botão de salvar, e a linha não muda de tamanho. Feche e abra a janela: continua «Em página inteira».
- Com «Em página inteira», abra um item pela página do projeto, pelo card do chat e pela busca (Ctrl K): ele aparece no lugar da página, na largura do conteúdo, com a barra lateral e o campo de escrever.
- Role a página do projeto até o fim, abra um item e aperte Esc (ou «Voltar»): a página volta na mesma rolagem, com o foco na linha do item.
- Em página, siga um link para outro item (por exemplo, «Foi substituída por:») e aperte «Voltar»: volta para a página de onde o primeiro item foi aberto, não para o item anterior.
- Com «No painel lateral», o botão de setas para fora na barra do painel abre o item em página só desta vez; «Abrir no painel lateral» volta ao painel, com o foco no mesmo botão. Em Configurações, a escolha continua «No painel lateral».
- Em página, «Editar» funciona como no painel: Esc fecha a edição primeiro, depois a página.
- Na janela larga, o item em página usa toda a largura do conteúdo, em duas colunas: à esquerda o texto grande, as ações e «Origem»; à direita, depois de uma linha fina, Estado, Projeto (clique leva ao projeto), Tipo, Criada e o Histórico. Tudo rola junto.
- Na janela estreita (720): «No painel lateral» continua por cima da lista, com o fundo escurecido; «Em página inteira» vira uma coluna só (texto, ações, Projeto, Origem, Histórico).

## Largura do conteúdo

- No chat, leve o ponteiro até a borda esquerda ou direita da coluna (logo fora dela): aparece um tracejado bem leve e o cursor vira a seta de redimensionar. Longe da borda, nada aparece.
- Arraste uma das bordas: a coluna cresce ou diminui dos dois lados ao mesmo tempo, continua no meio, e o texto se reacomoda enquanto arrasta, sem pular. O campo de escrever acompanha.
- Arraste até o fim: a coluna para no que cabe ao lado da barra lateral; para o outro lado, para quando as dicas do campo de escrever (`#` projeto, `@` pessoa, Shift ↵) ainda cabem numa linha.
- Solte, feche e abra a janela: a largura continua. Vale também na página do projeto e no item em página; Configurações não muda.
- Clique duas vezes numa borda: volta à largura padrão.
- Com Tab, chegue à borda direita (depois de «Enviar»): o tracejado aparece com o anel de foco; ← → mudam de 16 em 16, Home volta ao padrão. O leitor de tela diz «Largura do conteúdo» e o valor.
- Esconda a barra lateral (Ctrl B) ou abra um item ao lado: a coluna usa só o que cabe, e volta à largura escolhida quando o espaço volta. Numa janela de 720, a coluna usa o que cabe.
- Com a imagem aberta por cima, a busca ou um diálogo, as bordas não respondem.
- Uma rolagem perto da borda direita continua rolando, e as linhas do chat perto da borda continuam clicáveis.
- Em Configurações › Aparência, «Restaurar o padrão» fica apagado na largura padrão; depois de arrastar, volta a largura padrão.

## Mover um item

- Em «Escolher projeto» de um item, digite parte do nome e aperte Enter: o item muda de projeto e aparece «Desfazer» por 8 s (o botão não tem tecla).
- Pelo painel, «Mover de projeto»: o painel segue o item e a faixa «Movido para … · Desfazer» aparece no pé por 8 s (Ctrl Z também desfaz).

## Excluídos

- Na barra lateral, embaixo dos projetos, a linha «Excluídos» com a lixeira está sempre lá; o número só aparece quando há algo excluído.
- Exclua uma nota pelo «…» do card («Excluir a nota») e um item pelo painel. Abra «Excluídos»: a nota e o item aparecem, o mais novo em cima, com o tipo, o texto, o projeto e quando foi excluído.
- ↑ ↓ andam pelas linhas; Enter abre o item (ao lado ou em página, como estiver em Configurações); Esc volta.
- «Restaurar» numa nota e num item: eles voltam aos projetos e somem da lista; o número da barra lateral diminui.
- «Apagar definitivamente…» só existe na nota inteira e abre a mesma confirmação de antes. Um item sozinho só tem «Restaurar» e diz «Só a nota inteira pode ser apagada definitivamente.», com «Ver no chat».
- Sem nada excluído, a página diz «Nada excluído.».
- Num item em dois projetos, escolha de qual ele sai e digite o nome desse mesmo projeto: a lista diz «O item já está saindo de …».
- Feche a lista com Esc: o foco volta ao link «Escolher projeto».

## Cabeçalho do projeto

- Abra um projeto com repositório: o nome em 20 px; ao lado, «⋯»; embaixo, uma etiqueta por repositório (marca do GitHub, `dono/` apagado, o nome e uma seta) e uma linha só: «N itens · issues e PRs abertos · atualizado há … · Atualizar», com «Por tipo | Por data» no fim.
- «⋯» abre Renomear (F2), Trocar a cor, Vincular repositório, Excluir projeto… e, no pé, «Criado em …». Esc fecha e o foco volta ao «⋯».
- Uma etiqueta de repositório abre Abrir no GitHub (abre o navegador), Copiar o link (diz «Copiado») e Desvincular deste projeto, que vale na hora e não muda nada no GitHub.
- Num projeto criado à mão: no lugar das etiquetas, «Vincular repositório do GitHub» com borda, e sem «Atualizar».
- Em «Notas sem projeto»: sem «⋯»; F2 não faz nada.
- Na janela de 720×480 nada corta: as etiquetas ficam uma por linha.

## Renomear e excluir um projeto

- F2 (ou «⋯» › Renomear): o título vira um campo do mesmo tamanho, com o nome selecionado, e uma nota embaixo. Digite o nome de outro projeto e Enter: «Já existe um projeto chamado ….»; Esc volta ao nome de antes.
- Um nome novo e Enter: o título, a barra lateral, a busca e a lista do `#` passam a usar o nome novo; notas antigas com `#nome-antigo` continuam no projeto.
- No terminal: `ibid project rename <antigo> <novo>`.
- «⋯» › Excluir projeto…: o diálogo diz quantos itens vão juntos; o foco começa em «Cancelar». «Excluir projeto»: a janela vai para o Chat, o projeto some da barra lateral e a faixa «Desfazer» aparece sobre o campo por 8 s; Ctrl Z traz tudo de volta.
- Depois dos 8 s, «Excluídos» mostra o projeto numa linha («Projeto», N itens) com «Restaurar». Crie outro projeto com o mesmo nome e tente restaurar: a linha diz que o nome está em uso e pede outro nome.
- Uma nota nova com `#nome-do-excluído` não cai no projeto excluído.

## Cor livre do ícone

- No ícone do título (ou Shift F10 numa linha da barra lateral): a última amostra, com todas as cores, é «Outra cor…»; com o foco nela, o nome diz «· abre o seletor». ↵ abre o seletor embaixo, sem mudar a largura.
- Tab passa pela área, pela faixa de matiz e pelo campo «Hex»; as setas mexem 1 % (com Shift, 10 %); o leitor de tela diz «Saturação 62 %, claridade 84 %» e «Matiz 214°».
- Digite `#12G`: «#12G não é uma cor. Use 0 a 9 e A a F.» e «Aplicar» apagado. `#3A7BD5` e ↵: o ícone fica exatamente nessa cor, nos dois temas; da próxima vez, ela é a 10ª amostra.
- Esc no seletor volta às amostras; outro Esc fecha sem mudar nada.

## Por data

- Na linha de situação do projeto, «Por data»: os itens do mais novo para o mais antigo, sob «Hoje», «Ontem» e datas; cada linha começa pelo tipo. «N inativos», fechado, mostra o que não vale mais. Issues e PRs continuam embaixo.
- Feche e abra a janela: a escolha continua, em todos os projetos.

## Faixas de 8 s e o item em página

- Conclua um item pelo painel, pela página e exclua um projeto: cada faixa «Desfazer» começa na mesma linha vertical do texto de cima. Depois de um clique, nada mostra o anel de foco; só depois do teclado.
- Com o item em página numa janela larga (2000×900), a página fica no meio e o campo de escrever começa onde começa o texto e acaba onde acaba a coluna da direita.

## Busca (Ctrl K)

- Com um banco grande (milhares de notas), digite rápido na busca: as letras aparecem sem atraso e a lista acompanha a última palavra.
- Feche a busca com Esc: o foco volta para onde estava.
- Escolha uma pessoa: ela vira filtro; ⌫ com o campo vazio tira a pessoa do filtro.

## Novo projeto

- Crie um projeto à mão: a janela fecha e abre a página do projeto.
- Tente criar um projeto chamado «Notas sem projeto»: o nome é recusado como reservado.
- Na aba de repositórios, com o `gh` logado: a lista mostra os seus repositórios; marque dois e crie: os dois projetos aparecem na barra.
- Com a rede desligada, abra «Vincular repositórios» de um projeto que já tem repositório: aparece «Não lido» e os repositórios já vinculados, que dá para desmarcar e desvincular sem o GitHub.
- Feche o diálogo com Esc: o foco volta para quem o abriu.

## Configurações

- Abra Configurações: ↑ ↓ trocam de seção, Tab entra nela; abaixo de 960 px as seções viram abas.
- Em Modelo, clique em «Verificar de novo» (a seta circular): o próprio ícone vira um anel que gira por pelo menos meio segundo; o botão não muda de tamanho e continua com o foco.
- Em Modelo, troque haiku, sonnet, opus no seletor: vale na hora para a próxima nota.
- Em Instruções, escreva algo, troque de seção e volte: o texto não salvo continua lá; Ctrl S salva.
- Em GitHub, com o `gh` sem login: a frase diz o que fazer, com o comando e «Copiar».

## Uma janela só

- Com o ibid aberto, abra outro com o mesmo `IBID_DB`: o segundo mostra o título «O ibid já está aberto em outra janela», «Feche esta janela e use a que já está aberta.» e só «Fechar», que fecha essa janela.
- Com a janela aberta, rode `IBID_DB=/tmp/ibid-conferir/notas.db cargo run -q -p ibid-cli -- log`: a linha de comando funciona normalmente.
- Feche a primeira janela e abra de novo: abre normalmente (o sistema solta a trava quando o programa termina, mesmo se ele travar).

## Banco que não abre

- `printf lixo > /tmp/ibid-conferir/quebrado.db` e abra com `IBID_DB=/tmp/ibid-conferir/quebrado.db cargo run -p ibid-ui`: aparece «Não foi possível abrir o banco de notas»; «Copiar o erro» copia o caminho e o detalhe; «Abrir a pasta» abre a pasta; o arquivo continua com `lixo`.

## A janela em geral

- Olhe tudo nos dois temas: Atkinson Hyperlegible em todo lugar, horas em mono, nada cortado embaixo.
- Troque o tema do sistema com o ibid aberto: a janela troca junto.
- Com escala de 125 % ou 150 %: letras nítidas, linhas finas com um pixel.
- Ligue «reduzir animações» no sistema: nada desliza nem gira além do necessário; anote se o indicador de «Atualizando…» continua girando.
- Olhe a barra de tarefas e o Alt Tab: o nome é «ibid»; anote qual ícone aparece (ainda não há ícone próprio).
- Com o Orca ligado, passe com Tab por enviar, anexar, a barra, a busca, o painel e Configurações: cada controle diz o nome, e os avisos (nota organizada, faixa nova, algo não salvo, cor trocada) são lidos sozinhos.

## Decisões que são suas

Cada uma diz o que acontece hoje e a alternativa. Nenhuma foi mudada sem você.

- **Cancelar e o processo do modelo.** Hoje: o pedido de cancelar só é visto enquanto o ibid espera a resposta do modelo; um processo neto que o modelo solte com `setsid` escapa; cancelar e fechar a janela no mesmo instante pode deixar o modelo rodando por um instante. Alternativa: um vigia de processos e uma espera maior ao fechar.
- **Ctrl Z depois de mover.** Hoje: Ctrl Z com o campo vazio desfaz a nota inteira, não só o movimento; o «Desfazer» de 8 s depois de mover é só botão. Alternativa: o Ctrl Z desfaz o último movimento primeiro.
- **Ctrl Z depois de concluir.** Hoje: nos 8 s depois de «Concluir», Ctrl Z faz o mesmo que «Reabrir»; depois de mover não há tecla. Alternativa: nenhuma tecla em nenhum dos dois (como o board mostra), ou a tecla nos dois.
- **Ctrl K com a lista de mover aberta.** Hoje: não faz nada. Alternativa: fecha a lista e abre a busca.
- **Nomes de projeto com e sem acento.** Hoje: «ação» e «acao» são dois projetos diferentes. Alternativa: tratar como o mesmo nome (muda a regra do banco).
- **Um repositório em dois projetos.** Hoje: pode; a lista diz «já vinculado a notas e api». Alternativa: um repositório só pode estar vinculado a um projeto.
- **Onde abre a lista de mover.** Hoje: «Mover de projeto» do painel abre a lista fora do painel. Alternativa: a lista dentro do painel.
- **Item pendente.** Hoje: sem ações no painel, só «Responder no chat». Alternativa: permitir Mover e Desfazer (muda regras do core).
- **Clique na linha do projeto.** Hoje: clicar numa linha de item na página do projeto abre o painel. Alternativa: abrir só pelo texto do item.
- **Botão direito na barra lateral.** Hoje: abre a escolha de cor do projeto. Alternativa: um menu com mais ações.
- **Excluir um item só, para sempre.** Hoje: «Apagar definitivamente» só apaga a nota inteira (o core apaga mensagens, não itens); um item excluído sozinho só pode ser restaurado. Alternativa: apagar um item só (muda a regra do banco).
- **Desfazer um movimento ou uma edição depois dos 8 s.** Hoje: não há mais botão permanente; move-se ou edita-se de novo, e o histórico guarda os dois. Alternativa: voltar a ter um botão permanente de desfazer no painel.
- **Excluir um item movido ou editado.** Hoje: «Excluir» tira o item e as versões anteriores dele (de todos os projetos por onde passou); «Restaurar» traz tudo de volta. Alternativa: excluir só a última versão (era o que «Desfazer» fazia, e trazia a anterior de volta).
- **Onde clicar para pôr o cursor.** Hoje: clicar no texto abre «Editar» com o cursor no fim, não no ponto do clique (o Rune não diz onde foi o clique). Alternativa: quando o Rune disser, pôr o cursor no ponto.
- **«Voltar ao texto padrão» nas instruções.** Hoje: põe o texto padrão no campo e não salva; é preciso apertar «Salvar». Alternativa: salvar na hora.
- **«Lido pelo gh».** Hoje: Configurações › GitHub não diz o nome da conta. Alternativa: perguntar ao `gh` qual conta (uma chamada nova ao `gh`).
- **Configurações na janela estreita.** Hoje: abaixo de 960 px as seções viram abas no topo. Alternativa: uma lista que abre por cima.
- **Bloco de comando no escuro.** Hoje: fundo #000, contraste 1,18:1 com a página. Alternativa: um fundo um pouco mais claro que a página.
- **Cores de projeto e daltonismo.** Hoje: âmbar, oliva, musgo e verde ficam perto do vermelho de perigo para quem tem daltonismo vermelho-verde. Alternativa: trocar duas delas por tons mais distantes.
- **Reabrir e desfazer no mesmo instante.** Hoje: se «Reabrir» e o Ctrl Z da nota caem no mesmo instante, o Ctrl Shift Z seguinte pode trazer de volta só uma das duas coisas. Alternativa: tratar os dois como um passo só.
- **Segunda janela.** Hoje: a segunda janela é recusada, só com «Fechar». Alternativa: trazer a primeira para a frente (o Rune não oferece isso hoje).
- **Frases do GitHub na linha de comando.** Hoje: em terceira pessoa («acme/site vinculado ao projeto «notas».», «4 issues e 2 PRs lidos de acme/site.»). Alternativa: outro jeito de dizer, com os mesmos fatos.
- **«Notas sem projeto» como nome reservado.** Hoje: nenhum projeto pode se chamar «Notas sem projeto» nem «Notes without a project». Alternativa: só «inbox» reservado, como antes.
- **Notas sem marca que não foram organizadas.** Hoje: uma nota sem `#projeto` que falhou não aparece em nenhuma página de projeto, e a página «Notas sem projeto» mostra só as notas marcadas com `#inbox`. Alternativa: mostrar essas notas em «Notas sem projeto».
- **Velocidade com 10 000 itens.** Hoje: a busca e a página de projeto levam de 126 a 455 ms num banco de 10 000 itens (medido sem otimização). Alternativa: índices novos no banco.
- **Rascunho na página do projeto.** Hoje: o texto escrito na página de um projeto segue para a página de outro e é enviado com a marca deste outro (o campo é um só; o texto de ajuda com o nome do projeto some enquanto há texto). Alternativa: um rascunho por página.
- **Tipo do ícone do projeto.** Hoje: o ícone (repositório ou pasta) segue os repositórios vinculados agora, não a origem do projeto: vincular ou desvincular troca o ícone. Alternativa: guardar o tipo no projeto.
- **Cor numa fusão de projetos.** Hoje: o projeto que fica mantém a própria cor; só um que nunca teve cor recebe a do projeto absorvido. Alternativa: a cor do absorvido ganha.
- **A paleta de 8 cores.** Hoje: são 8 cores fixas para o ícone do projeto. Alternativa: mais cores, ou uma escolha livre.
- **Largura mínima do conteúdo.** Hoje: 608 px, a menor largura em que a barra do campo de escrever (as três dicas, «Escolher modelo» e «Enviar») cabe numa linha; fica só 32 px abaixo do padrão de 640. Alternativa: deixar as dicas se cortarem e permitir uma coluna mais estreita.
- **Uma parada de Tab para a largura.** Hoje: só a borda direita recebe o foco do teclado; as duas bordas se movem juntas. Alternativa: as duas bordas no Tab.
- **Lista de projetos sem limite.** Hoje: a barra lateral e a lista de mover mostram todos os projetos, sem limite nem busca própria na barra. Alternativa: limitar e rolar, ou agrupar.
- **Largura de «Copiar», «Copiado» e «Não copiado».** Hoje: o botão de copiar muda de largura (64 px, 67,5 px) quando o texto troca para «Não copiado»; reservar a largura maior escondia a versão do `gh` no rodapé da barra. Alternativa: um botão só com ícone, que pede uma peça nova no guia.
- **Configurações demora a abrir.** Hoje: a leitura das configurações espera atrás da leitura inicial das notas. A busca pelos programas instalados rodava até três vezes na partida e agora roda uma só vez; se era isso que atrasava na máquina do dono, só abrir a janela de verdade confirma. Se ainda demorar: medir e dar à leitura das configurações uma fila própria.
- **Instrução padrão em português.** Hoje: o texto padrão das instruções (`crates/core/src/prompt.rs`) usa «estrutura» e «afirmações» e fica em português mesmo com a janela em inglês. Alternativa: escrever o texto em inglês também e usar «organizar» e «item».
- **O que o Plano 4 não fez (lista da Tarefa 13).** Hoje: (1) o clique do mouse num link de seção deixa um anel de foco, porque o Rune não separa foco do mouse e do teclado; (2) não há testes de Page Up/Page Down na busca, no filtro da lista de mover e no campo do diálogo, porque o comportamento esperado não está definido; (3) o texto de exemplo dos campos não termina em reticências quando é cortado, porque o Rune não oferece isso; (4) a cena `novo-projeto-falhas-10` tem estados que não dá para alcançar; (5) sem conta no `gh`, a lista de repositórios em cache não mostra os erros de leitura; (6) a nota do rodapé do GitHub na barra lateral é uma região rolável com limite de altura; (7) o cabeçalho «Programa» está 8 px fora do board; (8) a data da leitura mais antiga não é recalculada por repositório; (9) vincular um repositório lê o projeto inteiro, uma vez por repositório; (10) desfazer uma nota sem nada em vigor é aceito pelo core; (11) uma sequência de dois movimentos não tem teste. Alternativa: cada item vira uma tarefa própria.
