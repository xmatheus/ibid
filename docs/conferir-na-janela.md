# Conferir na janela

O que os testes sem janela não mostram. Leva uns 15 minutos.

## Antes de começar

Abra o ibid com um banco descartável, para não tocar nas suas notas:

```
IBID_DB=/tmp/ibid-conferir/notas.db cargo run -p ibid-ui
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
   - Faça: escreva algo no campo e aperte Ctrl Z; depois, com o campo vazio, aperte Ctrl Z de novo.
   - Deve acontecer: o primeiro desfaz só o que foi escrito; o segundo desfaz a mensagem mais nova («Desfeita às …», com «Refazer»).

9. **Fechar enquanto guarda**
   - Faça: escreva uma nota, aperte Enter e feche a janela logo em seguida.
   - Deve acontecer: ao abrir de novo, a nota está no fluxo.

10. **Janela estreita**
    - Faça: estreite a janela até menos de 960 px.
    - Deve acontecer: a barra lateral some e aparece a faixa de cima com um botão. O botão abre a barra por cima do chat; Esc, um clique fora ou escolher Chat a fecham. Alargar a janela com ela aberta também fecha. A janela não fica menor que 720×480.

11. **Primeira leitura do GitHub**
    - Faça: com o `gh` logado e um repositório ligado a um projeto (`ibid github link …`), abra o ibid.
    - Deve acontecer: o rodapé da barra lateral mostra «Lendo issues e PRs do GitHub» e depois «Issues e PRs lidos agora»; no campo, `#` lista as issues abertas. O ibid só lê: nada muda no GitHub.
