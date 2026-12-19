// Atalhos dos boards novos (19/12, noite): ícones por nome e item escolhido na barra lateral. Só para os boards, não é código do app.
// Carregar depois de shell.js. <i data-ic="book" class="open"></i> vira o svg; <div class="app" data-at="api"> escolhe "api" na barra; data-add="a|b" acrescenta projetos à barra.
const IC = {
  book: '<path d="M3.5 12V3.5a1 1 0 0 1 1-1h8v9h-8a1 1 0 0 0 0 2h8"/>',
  folder: '<path d="M2 4h4l1.5 1.5H14v7H2z"/>',
  issue: '<circle cx="8" cy="8" r="5.5"/><circle cx="8" cy="8" r=".8" fill="currentColor"/>',
  'issue-closed': '<circle cx="8" cy="8" r="5.5"/><path d="m5.5 8 2 2 3-3.5"/>',
  pr: '<circle cx="4.5" cy="4" r="1.5"/><circle cx="4.5" cy="12" r="1.5"/><circle cx="11.5" cy="12" r="1.5"/><path d="M4.5 5.5v5M11.5 10.5V7a2 2 0 0 0-2-2H8"/>',
  'pr-merged': '<circle cx="4.5" cy="4" r="1.5"/><circle cx="4.5" cy="12" r="1.5"/><circle cx="11.5" cy="9" r="1.5"/><path d="M4.5 5.5v5M4.5 5.5c0 2 2 3.5 5.5 3.5"/>',
  person: '<circle cx="8" cy="5.5" r="2.5"/><path d="M3 13.5a5 5 0 0 1 10 0"/>',
  inbox: '<path d="M2.5 9.5 4.5 3.5h7l2 6v3h-11zM2.5 9.5H6l.5 1.5h3l.5-1.5h3.5"/>',
  chat: '<path d="M2.5 3.5h11v7h-6l-3 2.5v-2.5h-2z"/>',
  plus: '<path d="M8 3.5v9M3.5 8h9"/>',
  gear: '<path d="M6.50 3.65 L6.54 1.67 L9.46 1.67 L9.50 3.65 L11.02 4.53 L12.75 3.57 L14.22 6.10 L12.52 7.12 L12.52 8.88 L14.22 9.90 L12.75 12.43 L11.02 11.47 L9.50 12.35 L9.46 14.33 L6.54 14.33 L6.50 12.35 L4.98 11.47 L3.25 12.43 L1.78 9.90 L3.48 8.88 L3.48 7.12 L1.78 6.10 L3.25 3.57 L4.98 4.53z"/><circle cx="8" cy="8" r="1.75"/>',
  search: '<circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5 14 14"/>',
  check: '<path d="m3.5 8.5 3 3 6-7"/>',
  warn: '<path d="M8 2.5 14 13H2z"/><path d="M8 6.5v3M8 11.2v.1"/>',
  arrow: '<path d="M4 8h8M9 5l3 3-3 3"/>',
  x: '<path d="M4 4l8 8M12 4l-8 8"/>',
  down: '<path d="m4.5 6.5 3.5 3.5 3.5-3.5"/>',
  right: '<path d="m6.5 4.5 3.5 3.5-3.5 3.5"/>',
  out: '<path d="M6.5 3.5h-3v9h9v-3M9 2.5h4.5V7M13.5 2.5 8 8"/>',
  panel: '<rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="M6 3v10"/>',
  clip: '<path d="M13 7.5 8 12.5a3.2 3.2 0 0 1-4.5-4.5L9 2.5a2.1 2.1 0 0 1 3 3L6.5 11A1 1 0 0 1 5 9.5L9.5 5"/>',
  // 19/12, madrugada: seções dos ajustes (Modelo, Orientações, Dados; GitHub usa book) e programa de modelo (neutro, não é logo de ninguém)
  cpu: '<rect x="4" y="4" width="8" height="8" rx="1"/><path d="M6.5 1.5V4M9.5 1.5V4M6.5 12v2.5M9.5 12v2.5M1.5 6.5H4M1.5 9.5H4M12 6.5h2.5M12 9.5h2.5"/>',
  lines: '<path d="M2.5 4h11M2.5 8h11M2.5 12h6.5"/>',
  database: '<ellipse cx="8" cy="4" rx="5" ry="2"/><path d="M3 4v8c0 1.1 2.2 2 5 2s5-.9 5-2V4M3 8c0 1.1 2.2 2 5 2s5-.9 5-2"/>',
  offline: '<path d="M2 6.5a9 9 0 0 1 12 0M4.5 9.2a5.2 5.2 0 0 1 7 0M8 12.2v.1M2.5 2.5l11 11"/>', // já existia no código (icons.rs), faltava aqui
  terminal: '<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><path d="m4.5 6 2 2-2 2M8.5 10.5h3"/>',
};
for (const e of document.querySelectorAll('i[data-ic]'))
  e.outerHTML = `<svg class="ic ${e.className}" viewBox="0 0 16 16"${e.getAttribute('aria-label') ? ` role="img" aria-label="${e.getAttribute('aria-label')}"` : ''}>${IC[e.dataset.ic]}</svg>`;
for (const a of document.querySelectorAll('.app[data-add]')) {
  const plus = [...a.querySelectorAll('.sidebar .nav-item')].find(n => n.textContent.trim() === 'Novo projeto');
  for (const name of a.dataset.add.split('|')) plus?.insertAdjacentHTML('beforebegin', `<div class="nav-item"><span class="label">${name}</span><span class="count"></span></div>`);
}
if (typeof paintProjects === 'function') paintProjects();
for (const a of document.querySelectorAll('.app[data-at]'))
  for (const n of a.querySelectorAll('.sidebar .nav-item')) {
    n.classList.remove('is-selected');
    if (n.querySelector('.label')?.textContent === a.dataset.at) n.classList.add('is-selected');
  }
