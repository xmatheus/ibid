// Common frame of the boards: sidebar, writing field and light/dark copy. Boards only, not app code.
const SIDEBAR = `<aside class="sidebar">
    <div class="brand"><svg viewBox="0 0 89 89"><rect x="42" y="23" width="5" height="55" fill="currentColor"/><circle cx="44.5" cy="61" r="14.5" fill="none" stroke="currentColor" stroke-width="5"/><circle cx="44.5" cy="14" r="4" fill="var(--color-primary)"/></svg>ibid<span class="btn sm plain" title="Recolher a barra lateral" aria-label="Recolher a barra lateral"><svg class="ic" viewBox="0 0 16 16"><rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="M6 3v10"/></svg></span></div>
    <div class="find"><svg class="ic" viewBox="0 0 16 16"><circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5 14 14"/></svg><span class="grow">Buscar ou ir para</span><span class="kbd">Ctrl K</span></div>
    <div class="gap"></div>
    <div class="nav-item is-selected"><svg class="ic" viewBox="0 0 16 16"><path d="M2.5 3.5h11v7h-6l-3 2.5v-2.5h-2z"/></svg><span class="label">Chat</span></div>
    <div class="nav-item"><svg class="ic" viewBox="0 0 16 16"><path d="M2.5 9.5 4.5 3.5h7l2 6v3h-11zM2.5 9.5H6l.5 1.5h3l.5-1.5h3.5"/></svg><span class="label">Notas sem projeto</span><span class="count" title="2 tarefas ou dúvidas abertas">2</span></div>
    <div class="nav-head"><div class="nav-group">Projetos</div></div>
    <!--p--><div class="nav-item"><span class="label">notas</span><span class="count" title="3 tarefas ou dúvidas abertas">3</span></div>
    <div class="nav-item"><span class="label">api</span><span class="count" title="1 tarefa ou dúvida aberta">1</span></div>
    <div class="nav-item"><span class="label">site-institucional-da-cooperativa-2027</span><span class="count" title="12 tarefas ou dúvidas abertas">12</span></div>
    <div class="nav-item"><span class="label">infra</span><span class="count"></span></div>
    <!--/p--><div class="nav-item"><svg class="ic" viewBox="0 0 16 16"><path d="M8 3.5v9M3.5 8h9"/></svg><span class="label">Novo projeto</span></div>
    <div class="grow"></div>
    <div class="rule"></div>
    <div class="status"><span class="spin"></span>Lendo issues e PRs do GitHub</div>
    <div class="nav-item"><svg class="ic" viewBox="0 0 16 16"><path d="M6.50 3.65 L6.54 1.67 L9.46 1.67 L9.50 3.65 L11.02 4.53 L12.75 3.57 L14.22 6.10 L12.52 7.12 L12.52 8.88 L14.22 9.90 L12.75 12.43 L11.02 11.47 L9.50 12.35 L9.46 14.33 L6.54 14.33 L6.50 12.35 L4.98 11.47 L3.25 12.43 L1.78 9.90 L3.48 8.88 L3.48 7.12 L1.78 6.10 L3.25 3.57 L4.98 4.53z"/><circle cx="8" cy="8" r="1.75"/></svg><span class="label">Configurações</span></div>
  </aside>`;
const EN = [["Buscar ou ir para","Search or go to"],["Notas sem projeto","Notes without a project"],["Projetos","Projects"],["Novo projeto","New project"],["Recolher a barra lateral","Collapse the sidebar"],["Lendo issues e PRs do GitHub","Reading GitHub issues and PRs"],["Configurações","Settings"]];
const CLIP = '<svg class="ic" viewBox="0 0 16 16"><path d="M13 7.5 8 12.5a3.2 3.2 0 0 1-4.5-4.5L9 2.5a2.1 2.1 0 0 1 3 3L6.5 11A1 1 0 0 1 5 9.5L9.500 5"/></svg>';
const composer = (en, idle) => `<div class="composer${idle ? '' : ' is-focus'}"><div class="input">${idle ? '' : '<span class="caret"></span>'}<span class="ph">${en ? 'Write a note' : 'Escreva uma nota'}</span></div>
  <div class="bar"><span class="btn sm plain">${CLIP}${en ? 'Attach' : 'Anexar'}</span>
  <span class="hint"><span class="kbd">#</span>${en ? 'project' : 'projeto'}<span class="kbd">@</span>${en ? 'person' : 'pessoa'}<span class="kbd">Shift ↵</span>${en ? 'new line' : 'nova linha'}</span>
  <span class="grow"></span><span class="btn sm plain muted">Sonnet<svg class="ic" viewBox="0 0 16 16"><path d="m4.5 6.5 3.5 3.5 3.5-3.5"/></svg></span>
  <span class="btn sm primary is-disabled">${en ? 'Send' : 'Enviar'} <span class="kbd">↵</span></span></div></div>`;
for (const t of document.querySelectorAll('template[data-screen]'))
  for (const th of (t.dataset.themes || 'light dark').split(' ')) {
    const f = document.createElement('div'); f.className = 'frame'; f.dataset.theme = th;
    if (t.dataset.w) f.style.width = t.dataset.w + 'px';
    if (t.dataset.h) f.style.height = t.dataset.h === 'auto' ? 'auto' : t.dataset.h + 'px';
    if (t.dataset.name) f.dataset.id = `${t.dataset.name}-${t.dataset.w === '720' ? '720' : th}`;
    f.append(t.content.cloneNode(true)); t.before(f);
  }
// One screen alone, for the images: board.html#solo=name-dark shows only the frame data-name="name" in dark.
const SOLO = location.hash.match(/^#solo=(.+)/);
if (SOLO) { document.body.classList.add('solo'); document.querySelector(`.frame[data-id="${SOLO[1]}"]`)?.classList.add('x-solo') }
for (const e of document.querySelectorAll('[data-sidebar]')) {
  let h = SIDEBAR; const d = e.dataset;
  if (d.projects === 'none') h = h.replace(/<!--p-->[^]*<!--\/p-->/, '').replace('<span class="count" title="2 tarefas ou dúvidas abertas">2</span>', '<span class="count"></span>');
  if (d.foot !== undefined) h = h.replace(/<div class="status">[^]*?<\/div>/, d.foot ? `<div class="status">${d.foot}</div>` : '');
  if (d.sidebar === 'en') for (const [a, b] of EN) h = h.replaceAll(a, b);
  e.outerHTML = h;
}
for (const e of document.querySelectorAll('[data-composer]')) e.outerHTML = composer(e.dataset.composer === 'en', e.dataset.composer === 'idle');
// Project icon (19/12, small hours): repository when a GitHub repository is linked, folder when made by hand; the colour is the person's choice.
// Paints every icon followed by a known project's name and puts the icon on the sidebar's project rows. Boards only.
const PGLYPH = { book: '<path d="M3.5 12V3.5a1 1 0 0 1 1-1h8v9h-8a1 1 0 0 0 0 2h8"/>', folder: '<path d="M2 4h4l1.5 1.5H14v7H2z"/>' };
const PROJECTS = {
  'site-institucional-da-cooperativa-2027': ['book', 'amber'], 'api': ['book', 'teal'], 'notas': ['folder', 'violet'], 'infra': ['folder', ''],
  'notas-fiscais-importador-legado-cooperativa-sul': ['book', ''], 'notas-fiscais-importador-legado': ['book', ''], 'portal-transparencia-coopsul': ['book', ''],
  'relatórios trimestrais da diretoria e conselho fiscal': ['folder', ''], 'marketing-cooperativa-2027': ['folder', ''],
};
const pic = (kind, c, extra = '') => `<svg class="ic pic${c ? ' pc-' + c : ''}${extra}" viewBox="0 0 16 16">${PGLYPH[kind]}</svg>`;
function paintProjects() {
  for (const n of document.querySelectorAll('.sidebar .nav-item')) {
    const l = n.querySelector('.label'); if (!l || n.querySelector('svg')) continue;
    const [k, c] = PROJECTS[l.textContent.trim()] || ['folder', ''];
    l.insertAdjacentHTML('beforebegin', pic(k, c));
  }
  for (const g of document.querySelectorAll('svg.ic:not(.pic)')) {
    const p = PROJECTS[g.nextElementSibling?.textContent.trim()];
    if (!p || !/^(M3\.5 12V3\.5|M2 4h4)/.test(g.querySelector('path')?.getAttribute('d') || '')) continue;
    g.innerHTML = PGLYPH[p[0]]; g.classList.add('pic'); if (p[1]) g.classList.add('pc-' + p[1]);
  }
}
paintProjects();
