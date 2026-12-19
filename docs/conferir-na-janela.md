# Conferir na janela

O que os testes sem janela não mostram. Leva uns 15 minutos.

> A janela de verdade chama o `claude` e o `gh` de verdade. Organizar uma nota é uma chamada real ao modelo, na sua assinatura. O ibid só lê o GitHub.

## Antes de começar

Abra o ibid com um banco descartável, para não tocar nas suas notas:

```
mkdir -p /tmp/ibid-conferir && IBID_DB=/tmp/ibid-conferir/notas.db cargo run -p ibid-ui
```

Sem modelo escolhido, a janela abre com a faixa «Nenhum modelo configurado. Suas notas ficam guardadas, sem organizar.» e o comando para escolher um: confira a faixa antes de seguir. Escreva uma nota: ela fica no fluxo, sem organizar. Então escolha o modelo deste banco, num terminal:

```
IBID_DB=/tmp/ibid-conferir/notas.db cargo run -q -p ibid-cli -- config provider claude
```

Não precisa reabrir a janela: o modelo é procurado de novo a cada minuto, e as notas que ficaram guardadas são organizadas sozinhas (reabrir a janela também as organiza).

Todo comando `ibid` deste roteiro leva o mesmo `IBID_DB=/tmp/ibid-conferir/notas.db`: sem ele, o comando grava nas suas notas de verdade.

Para recomeçar do zero, apague `/tmp/ibid-conferir`.

## O que conferir

1. **Acentos com tecla morta e IME (Wayland)**
   - Faça: no campo de escrever, digite `ação, não, é, ç` usando as teclas mortas (`~` depois `a`, `´` depois `e`). Depois abra uma pergunta, clique em «Responder com texto» e digite o mesmo.
   - Deve acontecer: as letras saem acentuadas nos dois campos, sem `~a` solto nem letra repetida.

2. **Imagem colada**
   - Faça: tire um print (Print Screen), clique no campo e aperte Ctrl V.
   - Deve acontecer: a miniatura aparece acima da linha de baixo do campo; com Enviar, a nota mostra a imagem.

3. **Arrastar e soltar**
   - Faça: arraste uma imagem PNG ou JPEG do gerenciador de arquivos para a janela; depois arraste um PDF.
   - Deve acontecer: durante o arraste, o campo mostra «Solte para anexar à nota»; a imagem entra; o PDF fica de fora, com «Não anexado» e o motivo.

4. **«Anexar»**
   - Faça: clique em «Anexar».
   - Deve acontecer: abre o seletor de arquivos do sistema; a imagem escolhida entra no campo; Cancelar no seletor não muda nada.

5. **A janela acorda sozinha**
   - Faça: com um modelo configurado, envie uma nota e não mexa no mouse nem no teclado.
   - Deve acontecer: «Organizando» vira o resultado sozinho, sem precisar mover o mouse.

6. **Letras**
   - Faça: olhe o fluxo, a barra lateral e o campo, nos dois temas.
   - Deve acontecer: Atkinson Hyperlegible em todo lugar, sem letra borrada nem cortada embaixo; as horas em fonte mono.

7. **Tema do sistema**
   - Faça: com o ibid aberto, troque o sistema entre claro e escuro.
   - Deve acontecer: a janela troca de tema junto, sem reabrir.

8. **Ctrl Z**
   - Faça: escreva algo no campo e aperte Ctrl Z até o campo esvaziar; aperte Ctrl Z mais uma vez. Depois escreva uma nota com algo a organizar (por exemplo «revisar a migração do importador amanhã»), aperte Enter, espere ela ser organizada e, sem tocar no campo, aperte Ctrl Z.
   - Deve acontecer: enquanto o campo tem texto ou o que desfazer da escrita, o Ctrl Z é dele: desfaz o que foi escrito e nunca uma nota, nem com o campo já vazio. Enviar limpa o campo e o histórico dele; o Ctrl Z seguinte desfaz a nota organizada mais nova («Desfeita às …», com «Refazer»), e Ctrl Shift Z refaz.

9. **Fechar enquanto guarda**
   - Faça: escreva uma nota, aperte Enter e feche a janela logo em seguida.
   - Deve acontecer: se a nota ainda estiver sendo guardada, o campo diz «Guardando a nota; a janela fecha em seguida.» e a janela fecha sozinha logo depois; ao abrir de novo, a nota está no fluxo.

10. **Janela estreita**
    - Faça: estreite a janela até menos de 960 px, devagar, passando várias vezes de um lado para o outro dos 960 px.
    - Deve acontecer: a barra lateral some e aparece a faixa de cima com um botão e uma linha embaixo. O botão abre a barra por cima do chat; Esc, um clique fora ou escolher Chat a fecham. Alargar a janela com ela aberta também fecha. Nada pisca nem pula ao passar dos 960 px, e a janela não fica menor que 720×480.

11. **Primeira leitura do GitHub**
    - Faça: com o `gh` logado, crie um projeto ligado a um repositório seu (`github import` cria o projeto com o nome do repositório e lê as issues e os PRs dele) e abra o ibid:

      ```
      IBID_DB=/tmp/ibid-conferir/notas.db cargo run -q -p ibid-cli -- github import dono/repo
      mkdir -p /tmp/ibid-conferir && IBID_DB=/tmp/ibid-conferir/notas.db cargo run -p ibid-ui
      ```

    - Deve acontecer: o rodapé da barra lateral mostra «Lendo issues e PRs do GitHub» e depois «Issues e PRs lidos agora»; no campo, `#` lista as issues abertas. O ibid só lê: nada muda no GitHub.

12. **Tela com escala fracionária (HiDPI)**
    - Faça: com o sistema em escala de 125 % ou 150 %, abra o ibid; depois arraste a janela para outro monitor com escala diferente, se houver.
    - Deve acontecer: letras e linhas nítidas, sem borrão; as linhas finas (a da faixa de cima, a da barra lateral) com um pixel, sem sumir nem dobrar.

13. **Copiar um comando**
    - Faça: com a faixa de modelo à mostra (veja «Antes de começar»), selecione o comando da faixa com o mouse e copie com Ctrl C; cole num terminal. Quando a frase do rodapé do GitHub tiver um comando (com um repositório renomeado, ou com o `gh` deslogado), copie-o do mesmo jeito.
    - Deve acontecer: o texto colado é exatamente o comando, sem crases nem espaços a mais.

14. **Banco que não abre**
    - Faça: crie um arquivo que não é um banco e abra o ibid com ele:

      ```
      mkdir -p /tmp/ibid-conferir && printf lixo > /tmp/ibid-conferir/quebrado.db
      IBID_DB=/tmp/ibid-conferir/quebrado.db cargo run -p ibid-ui
      ```

      Aperte «Copiar o erro» e cole num editor; aperte «Abrir a pasta».
    - Deve acontecer: a tela «Não foi possível abrir o banco de notas»; o erro colado tem o caminho e o detalhe do SQLite; «Abrir a pasta» abre `/tmp/ibid-conferir` no gerenciador de arquivos (se não abrir, a tela diz onde a pasta fica). O arquivo `quebrado.db` continua com `lixo`.

15. **Nome e ícone na barra de tarefas**
    - Faça: com o ibid aberto, olhe a barra de tarefas e o alternador de janelas (Alt Tab).
    - Deve acontecer: o nome «ibid». O ibid ainda não define um ícone próprio: anote qual ícone aparece.

16. **Menos movimento**
    - Faça: ligue «reduzir animações» nas configurações de acessibilidade do sistema e use o ibid: envie uma nota, abra e feche a barra na janela estreita.
    - Deve acontecer: nada desliza nem gira além do necessário; as mudanças aparecem direto.

17. **Uma sessão longa**
    - Faça: deixe o ibid aberto por algumas horas (passando da meia-noite, se der), com notas enviadas de vez em quando.
    - Deve acontecer: «Hoje» e «Ontem» trocam na virada do dia; o rodapé do GitHub diz há quanto tempo leu e lê de novo a cada 15 minutos; a janela continua rápida.

18. **Leitor de tela (Orca)**
    - Faça: ligue o Orca (Super Alt S) e passe pelos controles com Tab: enviar, anexar, «Tentar», as ações de um cartão, a lista de `#`.
    - Deve acontecer: o Orca lê o nome de cada botão e link («Enviar», «Anexar», «Mais ações»…), a lista de `#` como lista com a opção escolhida, e avisa sozinho quando uma nota é organizada, quando uma faixa aparece e quando algo não foi guardado.
