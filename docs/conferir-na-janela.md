# Conferir na janela

O que os testes sem janela não mostram. Leva uns 15 minutos.

> A janela de verdade chama o `claude` e o `gh` de verdade. Organizar uma nota é uma chamada real ao modelo, na sua assinatura. O ibid só lê o GitHub.

## Antes de começar

Abra o ibid com um banco descartável, para não tocar nas suas notas:

```
mkdir -p /tmp/ibid-conferir && IBID_DB=/tmp/ibid-conferir/notas.db cargo run -p ibid-ui
```

Todo comando `ibid` deste roteiro leva o mesmo `IBID_DB=/tmp/ibid-conferir/notas.db`: sem ele, o comando grava nas suas notas de verdade. Para escolher o modelo deste banco:

```
IBID_DB=/tmp/ibid-conferir/notas.db cargo run -q -p ibid-cli -- config provider claude
```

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
   - Deve acontecer: ao abrir de novo, a nota está no fluxo.

10. **Janela estreita**
    - Faça: estreite a janela até menos de 960 px.
    - Deve acontecer: a barra lateral some e aparece a faixa de cima com um botão. O botão abre a barra por cima do chat; Esc, um clique fora ou escolher Chat a fecham. Alargar a janela com ela aberta também fecha. A janela não fica menor que 720×480.

11. **Primeira leitura do GitHub**
    - Faça: com o `gh` logado, ligue um repositório seu a um projeto deste banco e abra o ibid:

      ```
      IBID_DB=/tmp/ibid-conferir/notas.db cargo run -q -p ibid-cli -- github import dono/repo
      mkdir -p /tmp/ibid-conferir && IBID_DB=/tmp/ibid-conferir/notas.db cargo run -p ibid-ui
      ```

    - Deve acontecer: o rodapé da barra lateral mostra «Lendo issues e PRs do GitHub» e depois «Issues e PRs lidos agora»; no campo, `#` lista as issues abertas. O ibid só lê: nada muda no GitHub.
