'use strict';

// This capability is valid only for this server instance. Never persist it.
const token = location.hash.slice(1);
if (token) history.replaceState(null, '', location.pathname);
// Pasting the launch link after refreshing may only change the fragment.
window.addEventListener('hashchange', () => {
  if (location.hash && !session) location.reload();
});
const $ = id => document.getElementById(id);
const mobile = window.matchMedia('(max-width: 800px)');
const input = $('input');
const dialog = $('dialog');
const fresh = 'Open the fresh link from daf web in your terminal.';
const bytes = n => n < 1024 ? n + ' B' : (n / 1024).toFixed(1) + ' KiB';
let session, busy = false, filter = 'all', selection, groups;

function node(tag, text, cls) {
  const el = document.createElement(tag);
  if (text !== undefined) el.textContent = text;
  if (cls) el.className = cls;
  return el;
}

function icon(name) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  const use = document.createElementNS(svg.namespaceURI, 'use');
  use.setAttribute('href', '#' + name);
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  svg.append(use);
  return svg;
}

function button(text, action, cls, symbol) {
  const el = node('button', text, cls);
  el.type = 'button';
  el.onclick = action;
  if (symbol) el.prepend(icon(symbol));
  return el;
}

function copy(text) {
  const btn = button('Copy', async () => {
    try {
      await navigator.clipboard.writeText(text);
      btn.textContent = 'Copied';
    } catch {
      btn.textContent = 'Select text to copy';
    }
    setTimeout(() => btn.replaceChildren(icon('copy'), 'Copy'), 2000);
  }, 'link', 'copy');
  return btn;
}

function drawer(open) {
  const active = mobile.matches && open;
  $('library').classList.toggle('open', active);
  $('backdrop').hidden = !active;
  document.querySelector('main').inert = active;
  document.querySelector('header').inert = active;
  if (open) {
    $('search').focus();
    $('search').select();
  } else if (mobile.matches) {
    $('open').focus();
  }
}
$('open').onclick = () => drawer(true);
$('hide').onclick = $('backdrop').onclick = () => drawer(false);
mobile.addEventListener('change', () => drawer(false));
if (/Mac/.test(navigator.platform)) $('shortcut').textContent = '⌘ K';
document.addEventListener('keydown', event => {
  if (dialog.open) return;
  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
    event.preventDefault();
    drawer(true);
  }
  if (event.key === 'Escape' && $('library').classList.contains('open')) drawer(false);
});

// Each built-in topic has a default selector and up to two review roles.
const labels = {
  ai: 'AI', ml: 'Machine learning', arvr: 'AR / VR', cybersec: 'Cybersecurity',
  ollydbg: 'OllyDbg', masm: 'MASM', powerbuilder: 'PowerBuilder', node: 'Node.js',
  mysql: 'MySQL', postgres: 'PostgreSQL', sql: 'SQL', sqlite: 'SQLite'
};
function title(key) {
  return Object.hasOwn(labels, key) ? labels[key] : key.replaceAll('-', ' ').replace(/^./, c => c.toUpperCase());
}

function category(path) {
  switch (path.split('/')[0]) {
    case 'life': return 'Life sciences';
    case 'practice': return 'Business & design';
    case 'science': return 'Physical sciences';
    case 'technology': return 'Technology';
    default: return 'Code & data';
  }
}

function topics() {
  const result = new Map();
  for (const card of session.catalog) {
    const key = card.id.split('.')[0];
    const path = card.paths[0] || 'example.' + card.extensions[0];
    if (!result.has(key)) {
      const group = category(path);
      const symbol = {
        'Life sciences': 'leaf', 'Business & design': 'layers', 'Physical sciences': 'flask'
      }[group] || (/^db\/|\.sql$/.test(path) ? 'db' : 'code');
      result.set(key, {name: title(key), group, symbol, options: {}, terms: [title(key)]});
    }
    const topic = result.get(key);
    topic.terms.push(card.id, ...card.paths, ...card.extensions);
    for (const role of card.roles) topic.options[role] = path + (role === 'security' ? ' security' : '');
  }
  return result;
}

function pin(selector) {
  if (mobile.matches) drawer(false);
  submit('/kb ' + selector);
}

function renderLibrary() {
  const list = $('topics');
  list.replaceChildren();
  const query = $('search').value.toLowerCase().trim().split(/\s+/);
  const sorted = [...groups.values()].sort((a, b) => a.name.localeCompare(b.name));
  const sections = ['Code & data', 'Business & design', 'Technology', 'Physical sciences', 'Life sciences'];
  for (const section of sections) {
    let first = true;
    for (const topic of sorted) {
      if (topic.group !== section) continue;
      const terms = topic.terms.join(' ').toLowerCase();
      if (!query.every(term => terms.includes(term))) continue;
      const path = filter === 'all' ? topic.options.correctness || topic.options.security : topic.options[filter];
      if (!path) continue;
      if (first) list.append(node('h3', section));
      first = false;
      const active = topic === selection && (filter === 'all' || path === session.selector);
      const btn = button(topic.name, () => pin(active ? session.selector : path), '', path.endsWith(' security') ? 'shield' : topic.symbol);
      const mark = icon('pin');
      mark.classList.add('mark');
      btn.append(mark);
      btn.disabled = busy;
      btn.setAttribute('aria-pressed', active);
      btn.title = 'Pin ' + topic.name + ' · ' + path;
      list.append(btn);
    }
  }
  if (!list.childElementCount) {
    list.append(node('p', 'No matching topics.'), button('Show all topics', () => search(''), 'link', 'again'));
  }
}
$('search').oninput = () => {
  $('topics').scrollTop = 0;
  if (session) renderLibrary();
};
$('search').onkeydown = event => {
  if (event.key === 'Enter') $('topics').querySelector('button')?.click();
};
for (const btn of $('filters').children) {
  btn.onclick = () => {
    filter = btn.value;
    for (const other of $('filters').children) other.setAttribute('aria-pressed', other === btn);
    $('search').oninput();
  };
}
function search(query) {
  $('search').value = query;
  $('filters').firstElementChild.click();
  drawer(true);
}
function showDialog(title, ...content) {
  $('title').textContent = title;
  $('body').replaceChildren(...content);
  dialog.showModal();
}
$('dismiss').onclick = () => dialog.close();
$('setup').onclick = $('provider').onclick = () => {
  const sample = 'DAF_PROVIDER=openai DAF_MODEL="$MODEL_ID" daf web';
  showDialog('Provider setup',
    node('p', 'DAF reads provider settings in the terminal. Keep API keys out of this page and your questions.'),
    node('h3', '1. Choose your provider'),
    node('p', 'Set DAF_PROVIDER to openai, responses, anthropic or gemini. Supply DAF_API_KEY from your secret manager and set DAF_MODEL to the exact model ID.'),
    node('h3', '2. Start a new workspace'),
    node('p', 'For example, with DAF_API_KEY exported and MODEL_ID set in your shell, run'),
    node('pre', sample), copy(sample),
    node('p', 'Open the new terminal link. Questions, retained conversation and pinned references go to that provider.'),
    node('h3', 'Other providers'),
    node('p', 'Use DAF_ENDPOINT for a compatible service or choose exec and point DAF_EXEC to a trusted adapter. See docs/AI-PROVIDERS.md.'));
};
$('commands').onclick = $('help').onclick = () => showDialog('Commands and shortcuts',
  node('p', 'Press Ctrl K or ⌘ K to search. Enter submits a question or command. Shift Enter adds a line.'),
  node('h3', 'Local commands'),
  node('pre', '/help\n/status\n/soul\n/topics python\n/kb example.py\n/kb life/botany/ security\n/clear\n/reset'),
  node('p', 'A new pin replaces the current one. /clear removes the pin. /reset clears history and the pin.'),
  node('p', 'With a provider, /shadow followed by a question makes two calls for a proposal and independent checks.'),
  node('p', 'If you refresh this tab, reopen the link printed by daf web.'));
$('details').onclick = () => {
  if (!session) return showDialog('Session details', node('p', fresh));
  showDialog('Session details',
    node('pre', session.stats),
    node('p', 'Pinned references use ' + bytes(session.context_bytes) + ' of 2 KiB. Conversation history uses ' + bytes(session.history_bytes) + ' of 16 KiB.'),
    node('p', session.input_tokens + ' input tokens · ' + session.output_tokens + ' output tokens · ' + session.unmetered + ' calls without complete usage data.'),
    node('p', 'Values come from the provider. Context size in bytes is separate from token counts. All tabs on this server share a session.'));
};
$('reset').onclick = () => showDialog('Reset this session?',
  node('p', 'This clears the conversation and pinned topic for all tabs on this server. Usage counts stay intact.'),
  button('Reset session', () => { dialog.close(); submit('/reset', true); }, 'primary'));
$('context').onclick = () => {
  if (!session?.selector) return drawer(true);
  $('scroll').scrollTop = 0;
  $('pinned').querySelector('button')?.focus({preventScroll: true});
};

// Only identify fenced code. Model replies are always text.
function reply(text) {
  const content = document.createDocumentFragment();
  text.split(/^```[^\n]*$/m).forEach((part, i) => {
    if (part.trim()) content.append(node(i % 2 ? 'pre' : 'p', part.trim()));
  });
  return content;
}

function renderPinned() {
  const panel = $('pinned');
  panel.replaceChildren();
  panel.hidden = !session.selector;
  if (panel.hidden) return;
  const row = node('div', '', 'row');
  const meta = node('div', 'Pinned · ' + bytes(session.context_bytes), 'meta');
  meta.prepend(icon('pin'));
  row.append(meta, button('Remove', () => submit('/clear'), 'link', 'close'));
  panel.append(row, node('h2', selection?.name || session.selector));
  const roles = node('div', '', 'toolbar');
  if (selection) {
    for (const [role, path] of Object.entries(selection.options)) {
      const btn = button(title(role), () => pin(path));
      btn.setAttribute('aria-pressed', path === session.selector);
      roles.append(btn);
    }
    panel.append(roles);
  }
  // The CLI frames selected references as JSON lines with a plain-text preamble.
  for (const line of session.reference.split('\n')) {
    if (!line.startsWith('{')) continue;
    let card;
    try { card = JSON.parse(line); } catch { continue; }
    if (typeof card.text !== 'string') continue;
    const el = node('article');
    el.append(node('p', card.text), node('small', card.source));
    panel.append(el);
  }
  if (!panel.querySelector('article')) panel.append(reply(session.reference));
}

function render(data, notice, overflow = false) {
  session = data;
  groups = topics();
  selection = [...groups.values()].find(t => Object.values(t.options).includes(data.selector));
  const offline = data.provider === 'offline';
  $('count').textContent = data.catalog.length;
  $('count').title = 'Reference cards';
  $('model').textContent = offline ? 'Offline' : data.provider;
  $('provider').classList.toggle('online', !offline);
  $('welcome').textContent = offline
    ? 'Pin a topic to explore review notes offline, or connect a provider to ask a question.'
    : 'Ask a question or pin a topic to include its review notes in your next request.';
  $('setup').hidden = !offline;
  $('examples').replaceChildren();
  for (const [key, label] of [['postgres', 'PostgreSQL'], ['cybersec', 'Log privacy'], ['design', 'Design review']]) {
    const topic = groups.get(key);
    if (topic) $('examples').append(button(label, () => pin(topic.options.correctness || topic.options.security), '',
      topic.options.correctness ? topic.symbol : 'shield'));
  }
  $('intro').hidden = !!data.selector || data.messages.length > 0 || !!notice;
  $('context').classList.toggle('active', !!data.selector);
  $('topic-label').textContent = selection?.name || data.selector || 'Pin a topic';
  input.placeholder = offline ? 'Search topics or type /help' : 'Ask DAF or type /help';
  $('hint').textContent = offline ? 'Enter to search' : 'Shift Enter for a new line';
  const total = data.input_tokens + data.output_tokens;
  const tokens = data.unmetered && !total ? 'Unmetered' : total + (data.unmetered ? '+' : '') + ' tokens';
  $('usage').textContent = bytes(data.context_bytes) + ' pinned · ' + bytes(data.history_bytes) + ' history' +
    (offline ? '' : ' · ' + tokens);
  $('messages').replaceChildren();
  for (const msg of data.messages) {
    const article = node('article', '', msg.role);
    const row = node('div', '', 'row');
    row.append(node('strong', msg.role === 'user' ? 'You' : 'DAF'), copy(msg.text));
    article.append(row, reply(msg.text));
    $('messages').append(article);
  }
  $('notice').hidden = !notice;
  if (notice) {
    const row = node('div', '', 'row');
    $('notice').classList.toggle('command', !overflow);
    row.append(node('strong', overflow ? 'DAF · Too large to keep in history' : 'Command output'),
      copy(notice), button('Dismiss', () => render(session), 'link', 'close'));
    $('notice').replaceChildren(row, reply(notice));
  }
  renderPinned();
  renderLibrary();
  updateControls();
}
function updateControls() {
  $('send').disabled = busy || !session || !input.value.trim();
  $('reset').disabled = busy || !session;
  input.disabled = !session;
  for (const b of document.querySelectorAll('#pinned button, #examples button, #topics button')) b.disabled = busy;
}
input.oninput = updateControls;
input.onkeydown = e => {
  if (!e.isComposing && e.key === 'Enter' && !e.shiftKey) {
    e.preventDefault();
    if (!$('send').disabled) $('ask').requestSubmit();
  }
};
$('ask').onsubmit = event => {
  event.preventDefault();
  const value = input.value.trim();
  if (!value || !session || busy) return;
  if (/^\/reset(\s|$)/.test(value)) return $('reset').click();
  if (/^\/topics(\s|$)/.test(value) || (session.provider === 'offline' && !value.startsWith('/'))) {
    search(value.replace(/^\/topics\s*/, ''));
    input.value = '';
    return updateControls();
  }
  submit(value, true);
};

async function submit(command, typed = false) {
  if (busy) return;
  busy = true;
  updateControls();
  $('error').hidden = true;
  const start = Date.now();
  $('progress').hidden = false;
  $('progress').textContent = 'Working…';
  $('scroll').scrollTop = $('scroll').scrollHeight;
  const timer = setInterval(() => {
    $('progress').textContent = 'Waiting for DAF · ' + Math.floor((Date.now() - start) / 1000) + ' s';
  }, 1000);
  const draft = input.value;
  try {
    if (!token) throw new Error(fresh);
    const headers = {'X-DAF': token};
    const res = await fetch(command ? '/api/submit' : '/api/session', command ? {
      method: 'POST',
      headers: {...headers, 'Content-Type': 'application/json'},
      body: JSON.stringify({input: command})
    } : {headers});
    if (res.status === 401 || res.status === 403) throw new Error(fresh);
    const data = await res.json();
    if (!res.ok || data.error) throw new Error(data.error || 'DAF could not complete that request.');
    const pinning = /^\/kb\s/.test(command || '');
    const local = /^\/(help|status|soul)(\s|$)/.test(command || '');
    // The server returns a full reply even if the pair exceeds its history budget.
    const overflow = !!command && !data.session.messages.length
      && (!command.startsWith('/') || /^\/shadow\s/.test(command));
    render(command ? data.session : data, (local || overflow) && data.reply, overflow);
    if (typed && input.value === draft) input.value = '';
    $('scroll').scrollTop = pinning ? 0 : $('scroll').scrollHeight;
  } catch (error) {
    $('error').textContent = error instanceof TypeError || error instanceof SyntaxError
      ? 'Cannot reach DAF. Check the terminal and reopen the workspace link before retrying.' : error.message;
    $('error').hidden = false;
    if (!session) {
      $('model').textContent = 'Disconnected';
      input.placeholder = 'Session unavailable';
      if (token && error.message !== fresh) {
        $('error').append(button('Retry connection', () => submit(), 'link', 'again'));
      }
    }
  } finally {
    clearInterval(timer);
    busy = false;
    $('progress').hidden = true;
    updateControls();
  }
}
submit();
