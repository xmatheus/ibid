// Shortcuts for the new boards (19/12, evening): icons by name and the item chosen in the sidebar. Boards only, not app code.
// Load after shell.js. <i data-ic="book" class="open"></i> becomes the svg; <div class="app" data-at="api"> picks "api" in the sidebar; data-add="a|b" adds projects to the sidebar.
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
  refresh: '<path d="M13.5 8a5.5 5.5 0 1 1-1.6-3.9"/><path d="M13.5 2.5v3h-3"/>',
  gear: '<path d="M6.50 3.65 L6.54 1.67 L9.46 1.67 L9.50 3.65 L11.02 4.53 L12.75 3.57 L14.22 6.10 L12.52 7.12 L12.52 8.88 L14.22 9.90 L12.75 12.43 L11.02 11.47 L9.50 12.35 L9.46 14.33 L6.54 14.33 L6.50 12.35 L4.98 11.47 L3.25 12.43 L1.78 9.90 L3.48 8.88 L3.48 7.12 L1.78 6.10 L3.25 3.57 L4.98 4.53z"/><circle cx="8" cy="8" r="1.75"/>',
  search: '<circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5 14 14"/>',
  check: '<path d="m3.5 8.5 3 3 6-7"/>',
  warn: '<path d="M8 2.5 14 13H2z"/><path d="M8 6.5v3M8 11.2v.1"/>',
  arrow: '<path d="M4 8h8M9 5l3 3-3 3"/>',
  x: '<path d="M4 4l8 8M12 4l-8 8"/>',
  down: '<path d="m4.5 6.5 3.5 3.5 3.5-3.5"/>',
  right: '<path d="m6.5 4.5 3.5 3.5-3.5 3.5"/>',
  left: '<path d="m9.5 4.5-3.5 3.5 3.5 3.5"/>',
  out: '<path d="M6.5 3.5h-3v9h9v-3M9 2.5h4.5V7M13.5 2.5 8 8"/>',
  panel: '<rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="M6 3v10"/>',
  // «Abrir em página» / «Mostrar ao lado» of the item panel (EXPAND and COLLAPSE in icons.rs)
  expand: '<path d="M9.5 2.5h4v4M13.5 2.5 9 7M6.5 13.5h-4v-4M2.5 13.5 7 9"/>',
  collapse: '<path d="M13.5 2.5 9 7M9 3.5V7h3.5M2.5 13.5 7 9M7 12.5V9H3.5"/>',
  clip: '<path d="M13 7.5 8 12.5a3.2 3.2 0 0 1-4.5-4.5L9 2.5a2.1 2.1 0 0 1 3 3L6.5 11A1 1 0 0 1 5 9.5L9.5 5"/>',
  // 19/12, small hours: settings sections (Modelo, Orientações, Dados; GitHub uses book)
  cpu: '<rect x="4" y="4" width="8" height="8" rx="1"/><path d="M6.5 1.5V4M9.5 1.5V4M6.5 12v2.5M9.5 12v2.5M1.5 6.5H4M1.5 9.5H4M12 6.5h2.5M12 9.5h2.5"/>',
  lines: '<path d="M2.5 4h11M2.5 8h11M2.5 12h6.5"/>',
  database: '<ellipse cx="8" cy="4" rx="5" ry="2"/><path d="M3 4v8c0 1.1 2.2 2 5 2s5-.9 5-2V4M3 8c0 1.1 2.2 2 5 2s5-.9 5-2"/>',
  offline: '<path d="M2 6.5a9 9 0 0 1 12 0M4.5 9.2a5.2 5.2 0 0 1 7 0M8 12.2v.1M2.5 2.5l11 11"/>', // already in the code (icons.rs), missing here
  // 20/12: the trash and the item's actions row (ARROW_LEFT, BIN, PENCIL, FOLDER_MOVE in icons.rs)
  'arrow-left': '<path d="M12 8H4M7 5 4 8l3 3"/>',
  bin: '<path d="M2.5 4.5h11M6.5 4.5v-2h3v2M4 4.5l.7 9h6.6l.7-9M6.75 7v4M9.25 7v4"/>',
  pencil: '<path d="M10.5 3 13 5.5 6 12.5H3.5V10z"/>',
  'folder-move': '<path d="M2 4h4l1.5 1.5H14v7H2z"/><path d="M6 9h4.5M9 7.5 10.5 9 9 10.5"/>',
};
// Third-party marks, only to name the model programs in settings: 24×24 paths copied as fetched,
// filled in the row's text colour (never the brand colour). The same as crates/ui/assets/icons.rs.
const MARK = {
  claude: 'm4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z',
  cursor: 'M11.503.131 1.891 5.678a.84.84 0 0 0-.42.726v11.188c0 .3.162.575.42.724l9.609 5.55a1 1 0 0 0 .998 0l9.61-5.55a.84.84 0 0 0 .42-.724V6.404a.84.84 0 0 0-.42-.726L12.497.131a1.01 1.01 0 0 0-.996 0M2.657 6.338h18.55c.263 0 .43.287.297.515L12.23 22.918c-.062.107-.229.064-.229-.06V12.335a.59.59 0 0 0-.295-.51l-9.11-5.257c-.109-.063-.064-.23.061-.23',
  opencode: 'M22 24H2V0h20zM17 4.8H7v14.4h10z',
};
for (const e of document.querySelectorAll('i[data-ic]')) {
  const named = e.getAttribute('aria-label') ? ` role="img" aria-label="${e.getAttribute('aria-label')}"` : '';
  const mark = MARK[e.dataset.ic];
  e.outerHTML = mark
    ? `<svg class="ic mark ${e.className}" viewBox="0 0 24 24"${named}><path d="${mark}"/></svg>`
    : `<svg class="ic ${e.className}" viewBox="0 0 16 16"${named}>${IC[e.dataset.ic]}</svg>`;
}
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
