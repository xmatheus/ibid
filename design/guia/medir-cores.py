"""Gera candidatas de cor de destaque em OKLCH, mede cada uma e escreve o quadro de opções."""
import math, sys

def oklch_to_lin(L, C, h):
    a, b = C * math.cos(math.radians(h)), C * math.sin(math.radians(h))
    l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3
    return (4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s)

def enc(c): return 12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055
def dec(c): return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4

def oklch_hex(L, C, h):
    while True:  # reduz a saturação até caber no sRGB
        rgb = oklch_to_lin(L, C, h)
        if all(-0.0005 <= c <= 1.0005 for c in rgb) or C <= 0: break
        C -= 0.002
    return '#' + ''.join(f'{round(255 * enc(min(1, max(0, c)))):02x}' for c in rgb)

def lin(hexc): return tuple(dec(int(hexc[i:i + 2], 16) / 255) for i in (1, 3, 5))
def lum(hexc): r, g, b = lin(hexc); return 0.2126 * r + 0.7152 * g + 0.0722 * b
def contrast(a, b): x, y = sorted((lum(a), lum(b)), reverse=True); return (x + 0.05) / (y + 0.05)

def oklab(rgb):
    r, g, b = (max(0, c) for c in rgb)
    l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b) ** (1 / 3)
    m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b) ** (1 / 3)
    s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b) ** (1 / 3)
    return (0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s)

# Machado et al. 2009, severidade 1.0, em RGB linear
CVD = {'normal': ((1, 0, 0), (0, 1, 0), (0, 0, 1)),
       'protanopia': ((0.152286, 1.052583, -0.204868), (0.114503, 0.786281, 0.099216), (-0.003882, -0.048116, 1.051998)),
       'deuteranopia': ((0.367322, 0.860646, -0.227968), (0.280085, 0.672501, 0.047413), (-0.011820, 0.042940, 0.968881))}
def sim(hexc, kind): r = lin(hexc); return tuple(sum(m * c for m, c in zip(row, r)) for row in CVD[kind])
def dist(a, b, kind): return math.dist(oklab(sim(a, kind)), oklab(sim(b, kind)))

THEMES = {'light': dict(surface='#fbfbfa', ink='#1b1c1d', L=0.50, Lbg=0.95, Cbg=0.03,
                        status={'erro': '#c0392f', 'aviso': '#b4531a', 'sucesso': '#1d7a4f'}),
          'dark': dict(surface='#16181a', ink='#1b1c1d', L=0.78, Lbg=0.28, Cbg=0.05,
                       status={'erro': '#ee7b70', 'aviso': '#e8935a', 'sucesso': '#5cc08d'})}
HUES = [(200, 'ciano'), (230, 'azul-aço'), (255, 'azul'), (350, 'vinho')]
CHROMAS = [(0.08, 'contida'), (0.14, 'viva')]

def candidate(h, C, theme):
    t = THEMES[theme]
    p = oklch_hex(t['L'], C, h)
    on = '#ffffff' if theme == 'light' else t['ink']
    d = {k: min(dist(p, s, k) for s in t['status'].values()) for k in CVD}
    near = min(t['status'], key=lambda n: min(dist(p, t['status'][n], k) for k in CVD))
    return dict(primary=p, on=on, hover=oklch_hex(t['L'] - 0.05, C, h), bg=oklch_hex(t['Lbg'], t['Cbg'], h),
                text=contrast(p, t['surface']), onc=contrast(on, p), d=d, dmin=min(d.values()), near=near)

rows = []
for C, cn in CHROMAS:
    for h, hn in HUES:
        rows.append(dict(key=f'{hn}-{cn}', hue=h, hn=hn, C=C, cn=cn, light=candidate(h, C, 'light'), dark=candidate(h, C, 'dark')))

for r in rows:
    l, d = r['light'], r['dark']
    print(f"{r['key']:18} L {l['primary']} txt {l['text']:.1f} on {l['onc']:.1f} dmin {l['dmin']:.3f} ({l['near']}) | "
          f"D {d['primary']} txt {d['text']:.1f} on {d['onc']:.1f} dmin {d['dmin']:.3f} ({d['near']})")

if len(sys.argv) < 3: sys.exit()
out, rec_key = sys.argv[1], sys.argv[2]
rec_text = sys.argv[3]

def css(r):
    s = ''
    for th in ('light', 'dark'):
        c = r[th]
        s += (f'.k-{r["key"]}[data-theme="{th}"] {{ --color-primary:{c["primary"]}; --color-primary-hover:{c["hover"]}; '
              f'--color-on-primary:{c["on"]}; --color-primary-bg:{c["bg"]}; --color-focus:{c["primary"]} }}\n')
    return s

def cell(v, ok): return f'<td class="{"" if ok else "bad"}">{v}</td>'
def metric_rows():
    s = ''
    for r in rows:
        s += f'<tr class="{"rec" if r["key"] == rec_key else ""}"><td><b>{r["hn"]}</b> {r["cn"]}</td><td class="mono">{r["hue"]}° · {r["C"]}</td>'
        for th in ('light', 'dark'):
            c = r[th]
            s += (f'<td><i class="dot" style="background:{c["primary"]}"></i><span class="mono">{c["primary"]}</span></td>'
                  + cell(f'{c["text"]:.1f}', c['text'] >= 4.5) + cell(f'{c["onc"]:.1f}', c['onc'] >= 4.5)
                  + cell(f'{c["dmin"]:.2f} <small>{c["near"]}</small>', c['dmin'] >= 0.10))
        s += '</tr>\n'
    return s

def matrix(theme):
    s = f'<div class="grid">'
    for r in rows:
        s += (f'<div class="opt{" rec" if r["key"] == rec_key else ""}"><header><b>{r["hn"]}</b> · {r["cn"]}'
              f'<span class="mono">{r[theme]["primary"]}</span></header><div class="slot k-{r["key"]}" data-theme="{theme}"></div></div>')
    return s + '</div>'

html = f'''<!DOCTYPE html>
<html lang="pt-BR">
<meta charset="utf-8">
<title>ibid · cor de destaque por critério</title>
<link rel="stylesheet" href="../../guia/tokens.css">
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Atkinson+Hyperlegible+Next:wght@400;600&family=Atkinson+Hyperlegible+Mono:wght@400;600&display=block">
<style>
  * {{ box-sizing:border-box }}
  body {{ margin:0; padding:var(--space-5); background:var(--color-fill-1); color:var(--color-text); font:var(--text-body)/var(--leading-body) var(--font-sans) }}
  h1 {{ font-size:var(--text-title); line-height:var(--leading-title); margin:0 }}
  h2 {{ font-size:var(--text-body); margin:var(--space-5) 0 var(--space-2) }}
  p, li {{ color:var(--color-text-muted); font-size:var(--text-small); line-height:var(--leading-small); max-width:92ch }}
  p {{ margin:0 0 var(--space-2) }} ol {{ margin:0 0 var(--space-2); padding-left:var(--space-4) }}
  p b, li b {{ color:var(--color-text) }}
  .mono {{ font:var(--text-mono)/var(--leading-mono) var(--font-mono) }}
  .legend {{ background:var(--color-surface); border:var(--stroke) solid var(--color-border); border-radius:var(--radius-lg); padding:var(--space-3) var(--space-4); margin:var(--space-3) 0 }}
  .legend h3 {{ margin:0 0 var(--space-1); font-size:var(--text-body) }}
  table {{ border-collapse:collapse; font-size:var(--text-small); line-height:var(--leading-small); background:var(--color-surface); border:var(--stroke) solid var(--color-border); border-radius:var(--radius-lg) }}
  th {{ text-align:left; font-weight:400; color:var(--color-text-muted); padding:var(--space-2) var(--space-3) }}
  td {{ padding:var(--space-1) var(--space-3); border-top:var(--stroke) solid var(--color-divider); white-space:nowrap }}
  td small {{ color:var(--color-text-muted) }}
  td.bad {{ color:var(--color-danger-text); background:var(--color-danger-bg) }}
  tr.rec td:first-child {{ box-shadow:inset 3px 0 0 var(--color-text) }}
  .dot {{ display:inline-block; width:12px; height:12px; border-radius:var(--radius-full); margin-right:var(--space-2); vertical-align:-1px }}
  .grid {{ display:grid; grid-template-columns:repeat(4,minmax(0,1fr)); gap:var(--space-3) }}
  .opt {{ border:var(--stroke) solid var(--color-border); border-radius:var(--radius-lg); overflow:hidden; background:var(--color-surface) }}
  .opt.rec {{ border-color:var(--color-text); box-shadow:0 0 0 1px var(--color-text) }}
  .opt > header {{ display:flex; justify-content:space-between; padding:var(--space-2) var(--space-3); font-size:var(--text-small); border-bottom:var(--stroke) solid var(--color-divider); color:var(--color-text-muted) }}
  .opt > header b {{ color:var(--color-text) }}

  /* tela de chat em miniatura, igual em todas as opções */
  .slot {{ display:grid; grid-template-columns:104px 1fr; height:304px; background:var(--color-surface); color:var(--color-text); font-size:12px; line-height:16px }}
  .side {{ background:var(--color-fill-1); border-right:var(--stroke) solid var(--color-divider); padding:var(--space-2) }}
  .side .brand {{ display:flex; align-items:center; gap:var(--space-1); font-weight:600; margin-bottom:var(--space-2) }}
  .side .brand svg {{ width:16px; height:16px; --acc:var(--color-primary) }}
  .side .it {{ padding:var(--space-1) var(--space-2); border-radius:var(--radius-sm); color:var(--color-text-muted) }}
  .side .it.on {{ background:var(--color-tint-selected); color:var(--color-text); box-shadow:inset 2px 0 0 var(--color-primary) }}
  .main {{ display:flex; flex-direction:column; padding:var(--space-2) var(--space-3); min-width:0 }}
  .msgs {{ flex:1; display:flex; flex-direction:column; justify-content:flex-end; gap:var(--space-2) }}
  .meta {{ color:var(--color-text-muted); font-size:11px }}
  .hl {{ background:var(--color-primary-bg); border-radius:var(--radius-sm); padding:0 2px }}
  .card {{ border:var(--stroke) solid var(--color-border); border-radius:var(--radius-md); overflow:hidden; font:11px/16px var(--font-mono) }}
  .card div {{ padding:1px var(--space-2) }}
  .card .h {{ font-family:var(--font-sans); display:flex; justify-content:space-between }}
  .rem {{ background:var(--color-removed-bg); color:var(--color-removed-text); text-decoration:line-through }}
  .add {{ background:var(--color-added-bg); color:var(--color-added-text) }}
  .link {{ color:var(--color-primary) }}
  .st {{ display:flex; gap:var(--space-1) }}
  .st span {{ padding:0 var(--space-1); border-radius:var(--radius-sm); font-size:11px }}
  .comp {{ margin-top:var(--space-2); border:var(--stroke) solid var(--color-border); border-radius:var(--radius-md); padding:var(--space-2);
           outline:var(--focus-ring) solid var(--color-focus); outline-offset:1px; display:flex; justify-content:space-between; align-items:center; gap:var(--space-2) }}
  .comp .ph {{ color:var(--color-text-placeholder) }}
  .send {{ background:var(--color-primary); color:var(--color-on-primary); border-radius:var(--radius-sm); padding:2px var(--space-2); font-weight:600; white-space:nowrap }}
  {''.join(css(r) for r in rows)}
</style>

<template id="mock">
  <div class="side">
    <div class="brand"><svg viewBox="0 0 89 89"><rect x="42" y="23" width="5" height="55" fill="currentColor"/><circle cx="44.5" cy="61" r="14.5" fill="none" stroke="currentColor" stroke-width="5"/><circle cx="44.5" cy="14" r="4" fill="var(--acc)"/></svg>ibid</div>
    <div class="it on">notas</div><div class="it">api</div><div class="it">site</div><div class="it">Caixa de entrada</div>
  </div>
  <div class="main">
    <div class="msgs">
      <div><div>o login voltou, pr 19 resolveu</div><div class="meta">13h40 · você</div>
        <div class="st"><span style="background:var(--color-success-bg);color:var(--color-success-text)">tarefa concluída</span><span style="background:var(--color-warn-bg);color:var(--color-warn-text)">issue 14 fechada</span><span style="background:var(--color-danger-bg);color:var(--color-danger-text)">falhou</span></div></div>
      <div><div>mudamos pra sqlite. o <span class="hl">@João</span> revê a migração até sexta</div><div class="meta">14h02 · você · Sonnet</div></div>
      <div class="card"><div class="h"><b>Decisão · notas</b><span class="link">ver no projeto</span></div><div class="rem">Banco: Postgres</div><div class="add">Banco: SQLite</div></div>
    </div>
    <div class="comp"><span class="ph">Escreva uma nota…</span><span class="send">Enviar ↵</span></div>
  </div>
</template>

<h1>ibid · cor de destaque por critério</h1>
<p>Oito candidatas geradas por regra, não por gosto: quatro matizes das zonas que as cores de estado deixam livres, cada um em duas saturações. Dentro de cada tema todas têm a mesma luminosidade (0,50 no claro, 0,78 no escuro, em OKLCH), então a única coisa que muda entre vizinhas é o matiz ou a saturação.</p>

<div class="legend">
  <h3>Recomendação pelos números: {rec_key.replace('-', ', ')}</h3>
  <p>{rec_text}</p>
</div>

<h2>Como cada uma foi medida</h2>
<ol>
  <li><b>Contraste de texto e de componente</b> (WCAG 1.4.3 e 1.4.11): a cor sobre o fundo. Mínimo 4,5 para servir de link; 3,0 basta para anel de foco e contorno.</li>
  <li><b>Contraste do rótulo</b> dentro do botão principal. Mínimo 4,5.</li>
  <li><b>Distância até a cor de estado mais próxima</b> (erro, aviso, sucesso), em OKLab, tomando o pior caso entre visão normal, protanopia e deuteranopia simuladas. Quanto maior, menos se confunde. O corte de 0,10 é escolha minha, não uma norma; abaixo dele a célula fica marcada.</li>
</ol>
<table>
  <tr><th rowspan="2">Candidata</th><th rowspan="2">Matiz · saturação</th><th colspan="4">Tema claro</th><th colspan="4">Tema escuro</th></tr>
  <tr><th>Cor</th><th>Sobre o fundo</th><th>Rótulo</th><th>Dist. ao estado</th><th>Cor</th><th>Sobre o fundo</th><th>Rótulo</th><th>Dist. ao estado</th></tr>
  {metric_rows()}
</table>

<h2>Na tela de chat, tema claro</h2>
<p>A cor aparece onde apareceria no app: o pingo do logo, o projeto selecionado, a menção, o link, o anel de foco do campo e o botão de enviar. Os três estados ao lado servem para ver se ela se confunde com eles. Linha de cima: saturação contida; linha de baixo: viva.</p>
{matrix('light')}
<h2>Na tela de chat, tema escuro</h2>
{matrix('dark')}

<script>
  for (const s of document.querySelectorAll('.slot')) s.append(document.getElementById('mock').content.cloneNode(true));
</script>
</html>
'''
open(out, 'w').write(html)
