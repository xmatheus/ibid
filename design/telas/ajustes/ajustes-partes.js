// Repeated pieces of the settings boards (01 and 02). Swapped into the templates ({{NAME}}) before shell.js builds the frames.
// Boards only, not app code. Texts as they are in crates/ui/src/i18n/settings.rs.
const GUIDE = `Você estrutura notas pessoais. Leia a mensagem do usuário e devolva afirmações organizadas.

1. Quebre a mensagem em itens que se sustentam sozinhos: cada item deve fazer sentido lido fora da mensagem.
2. Escreva cada item no idioma da mensagem.
3. Se o item novo cobre menos projetos que o antigo que ele substituiria, pergunte.
4. Pergunte apenas quando errar custaria uma decisão válida escondida; caso contrário, \`question\` é null.`;
const ADDED = `\n"site" sem projeto marcado quer dizer site-institucional-da-cooperativa-2027.`;
const NOUSE = 'ainda sem suporte no ibid';
const SECS = [['Modelo', 'cpu'], ['Instruções', 'lines'], ['GitHub', 'book'], ['Aparência', 'panel'], ['Dados', 'database']];
// Aparência: where an item opens, in the same .seg as the model; the help line turns into the failure in the same height
const OPENING = (page, failed) => `<p class="lead">Como os itens abrem.</p><div class="ffield"><span class="flabel">Abrir itens</span><div class="seg"><span class="opt${page ? '' : ' is-selected'}">No painel lateral</span><span class="opt${page ? ' is-selected' : ''}">Em página inteira</span></div>${failed ? '<p class="help" style="color:var(--color-danger-text)"><b>Não salvo</b> o banco de notas não respondeu</p>' : '<p class="help">Vale para o próximo item que você abrir.</p>'}</div>`;
const ATTN = '<i data-ic="warn" class="attn" aria-label="1 repositório não respondeu"></i>';
// section list: sel = the chosen one; focus = has keyboard focus; attn = section with the warning on the right
const nav = (sel, focus, attn = 'GitHub', keys = true) => SECS.map(([n, ic]) =>
  `<div class="nav-item${n === sel ? ' is-selected' : ''}${n === focus ? ' is-focus' : ''}" role="tab"><i data-ic="${ic}"></i><span class="label">${n}</span>${n === attn ? ATTN : ''}</div>`).join('')
  + (keys ? `<div class="keys"><span class="kbd">↑ ↓</span>seções<span class="kbd">Tab</span>entrar</div>` : '');
const tabs = (sel, focus, attn = 'GitHub') => `<div class="seg" role="tablist">${SECS.map(([n, ic]) =>
  `<span class="opt${n === sel ? ' is-selected' : ''}${n === focus ? ' is-focus' : ''}"><i data-ic="${ic}"></i>${n}${n === attn ? ATTN : ''}</span>`).join('')}</div>`;
// each program with its own mark (a fixed table, no network)
const MARKS = { 'Claude Code': 'claude', OpenCode: 'opencode', Cursor: 'cursor' };
const prog = (name, meta, { on, off, sub } = {}) =>
  `<div class="item prog${off ? ' is-past' : ''}"><span class="check radio${on ? ' is-on' : ''}${off ? ' is-disabled' : ''}"></span><i data-ic="${MARKS[name]}"></i><div class="tx">${name}${sub ? `<div class="sub">${sub}</div>` : ''}</div><span class="meta">${meta}</span></div>`;
const PROGRAMS = prog('Claude Code', 'instalado · 2.1.4', { on: 1 }) + prog('OpenCode', 'instalado', { off: 1, sub: NOUSE }) + prog('Cursor', 'não instalado', { off: 1, sub: NOUSE });
const SEG = (focus) => `<div class="seg"><span class="opt">Haiku</span><span class="opt is-selected${focus ? ' is-focus' : ''}">Sonnet</span><span class="opt">Opus</span></div>`;
const MODEL_FIELD = (focus) => `<div class="ffield"><span class="flabel">Modelo do Claude Code</span>${SEG(focus)}<p class="help">Vale a partir da próxima nota; também muda no campo de escrever.</p></div>`;
// turning: «Procurar de novo» right after a press: its own icon becomes the ring, in the same box, for at least 600 ms.
const PROG_HEAD = (look = true, turning = false) => `<div class="group-head">Programa<span class="end">${look ? `<span class="btn-ic" title="Verificar de novo" aria-busy="${turning}">${turning ? '<span class="spin"></span>' : '<i data-ic="refresh"></i>'}</span>` : ''}</span></div>`;
const MODEL_LEAD = '<p class="lead">O programa que organiza as notas. Ele recebe cada nota com as ferramentas desligadas e só devolve texto.</p>';
const MODELO = `${MODEL_LEAD}<div class="group">${PROG_HEAD()}${PROGRAMS}</div>${MODEL_FIELD()}`;
const GUIDE_LEAD = '<p class="lead">Um texto seu que vai junto com cada nota para o modelo, dizendo como organizar. Vale para todos os projetos.</p>';
const saved = (left, btn = '<span class="btn sm bordered is-disabled">Salvar <span class="kbd">Ctrl S</span></span>', restore = '<span class="link neutral">Restaurar o padrão</span>') =>
  `<div class="saved">${left}<span class="grow"></span>${restore}${btn}</div>`;
const ORIENT = `${GUIDE_LEAD}<div class="field is-area is-tall is-focus" aria-label="Instruções para o modelo">${GUIDE}${ADDED}<span class="caret"></span></div>
${saved('<span>Alterações não salvas</span>', '<span class="btn sm primary">Salvar <span class="kbd">Ctrl S</span></span>')}`;
const GH_LEAD = '<p class="lead">O ibid só lê issues e PRs dos repositórios vinculados aos seus projetos. Nada é escrito, comentado ou fechado no GitHub.</p>';
// the error comes out whole, on a line below the name, never cut in the right column
const repo = (name, meta, bad) => bad
  ? `<div class="item"><i data-ic="warn" class="attn"></i><div class="tx"><span class="mono">${name}</span><div class="sub" style="color:var(--color-danger-text)">${meta}</div></div></div>`
  : `<div class="item"><i data-ic="book"></i><div class="tx mono" style="line-height:24px">${name}</div><span class="meta">${meta}</span></div>`;
const REPOS = (meta = 'lido há 12 min') => ['cooperativa-sul/site-institucional-da-cooperativa-2027', 'cooperativa-sul/api', 'cooperativa-sul/design-tokens-portal'].map(n => repo(n, meta)).join('');
const R_BAD = repo('cooperativa-sul/relatorios-conselho', 'não respondeu às 14h20 · lido às 13h08', true);
const GH_ACCOUNT = '<div class="line"><span class="k">Lido pelo</span><span><span class="mono">gh</span>, na conta joaopedro-coop</span></div>';
const GH_REPOS_HEAD = (btn = '<span class="btn sm bordered">Ler agora</span>') => `<div class="line"><span class="k">Repositórios</span><span class="grow"></span>${btn}</div>`;
const GITHUB = `${GH_LEAD}${GH_ACCOUNT}${GH_REPOS_HEAD()}${REPOS()}${R_BAD}`;
const PATH = '~/.local/share/ibid/notas.db';
const DADOS_LEAD = '<p class="lead">Todas as notas ficam num arquivo só, nesta máquina, com as imagens numa pasta ao lado.</p>';
const DADOS = `${DADOS_LEAD}<div class="line"><span class="k">Arquivo</span><span class="mono">${PATH}</span></div><div class="line"><span class="k">Tamanho</span><span>2,4 MB</span><span class="grow"></span><span class="btn sm bordered">Abrir a pasta</span></div>`;
const SIDE = `<aside data-sidebar data-foot='<i data-ic="warn" class="danger"></i><span class="grow">3 de 4 repositórios lidos</span><span class="link neutral">Tentar de novo</span>'></aside>`;
const TOP = `<div class="topbar"><span class="btn sm plain" aria-label="Abrir a barra lateral: issues e PRs não lidos"><i data-ic="panel"></i><i data-ic="warn" class="attn"></i></span><div class="find"><i data-ic="search"></i><span class="grow">Buscar ou ir para</span><span class="kbd">Ctrl K</span></div></div>`;
// whole screen: wide (1280) or narrow (720), with the chosen section and the body
const wide = (sel, body, focus) => `<div class="app ibid" data-at="Configurações">${SIDE}<main class="main"><div class="page"><div class="settings-split"><div class="sections" role="tablist" aria-orientation="vertical"><h1>Configurações</h1>${nav(sel, focus)}</div><div class="body" role="tabpanel"><h1>${sel}</h1>${body}</div></div></div></main></div>`;
const narrow = (sel, body, focus) => `<div class="app is-narrow ibid"><main class="main">${TOP}<div class="page"><div class="col settings-narrow"><h1>Configurações</h1>${tabs(sel, focus)}${body}</div></div></main></div>`;
const P = {
  SIDE, TOP,
  W_MODELO: wide('Modelo', MODELO), N_MODELO: narrow('Modelo', MODELO, 'Modelo'),
  W_ORIENT: wide('Instruções', ORIENT), N_ORIENT: narrow('Instruções', ORIENT),
  W_GITHUB: wide('GitHub', GITHUB, 'GitHub'), N_GITHUB: narrow('GitHub', GITHUB),
  W_DADOS: wide('Dados', DADOS), N_DADOS: narrow('Dados', DADOS),
};
// each board calls this after defining its own pieces
function fillTemplates(extra = {}) {
  const all = { ...P, ...extra };
  for (const t of document.querySelectorAll('template[data-screen]'))
    for (let i = 0; i < 3; i++) t.innerHTML = t.innerHTML.replace(/\{\{(\w+)\}\}/g, (_, k) => all[k]);
}
