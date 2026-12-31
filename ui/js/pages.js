import { t, num, rtl, setLang } from './i18n.js';
import { call } from './platform.js';
import { $, $$, esc, el, ic, ltr, logo } from './util.js';
import { S, set, saveNow } from './store.js';
import { DEFAULTS, keyOf, pretty, combo, setKey, resetKeys, actionFor } from './keys.js';
import * as files from './files.js';
import { icons } from './marks.js';

export const VERSION = '0.3.1';
export const TOOLS = { tools: ['rename', 'attr', 'zip', 'conv', 'sync', 'unlock'], space: ['size', 'dup', 'clean', 'empty'], system: ['info', 'drv', 'apps', 'boot', 'disk'], protect: ['vault', 'shred', 'undel', 'hash'] };

const tool = k => (k === 'files' || k === 'zip' ? `<button class="tl" data-go="files"><b>${esc(t('t_' + k))}</b><span>${esc(t('d_' + k))}</span></button>` : `<div class="tl off"><b>${esc(t('t_' + k))}<em>${esc(t('soon'))}</em></b><span>${esc(t('d_' + k))}</span></div>`);
export function home(go) {
  const e = el(`<div class="page"><div class="wrap"><div class="hh"><h1>${esc(t('allTools'))}</h1><input type="text" placeholder="${esc(t('findTool'))}" aria-label="${esc(t('findTool'))}"></div><div class="grps"></div></div></div>`);
  const draw = () => {
    const q = $('input', e).value.trim().toLowerCase(), ok = k => !q || (t('t_' + k) + ' ' + t('d_' + k)).toLowerCase().includes(q);
    const h = [['files', ['files']], ...Object.entries(TOOLS)].map(([s, v]) => { v = v.filter(ok); return v.length ? `<section><h2>${ic(s, 18)}${esc(t(s))}</h2><div class="tls">${v.map(tool).join('')}</div></section>` : ''; }).join('');
    $('.grps', e).innerHTML = h || `<p class="none">${esc(t('noTool'))}</p>`;
    for (const b of $$('[data-go]', e)) b.onclick = () => go('files');
  };
  $('input', e).oninput = draw; draw();
  return e;
}
export const section = s => el(`<div class="page"><div class="wrap"><h1>${esc(t(s))}</h1><div class="tls big">${TOOLS[s].map(tool).join('')}</div></div></div>`);

const COLORS = ['blue', 'violet', 'copper', 'graphite'];
let part = 'general';
export function settings(redraw) {
  const e = el(`<div class="page"><div class="wrap nar"><h1>${esc(t('settings'))}</h1><div class="stabs" role="tablist">${['general', 'files', 'keys', 'about'].map(k => `<button role="tab" data-k="${k}" aria-selected="${k === part}">${esc(t(k))}</button>`).join('')}</div><div class="sb"></div></div></div>`);
  for (const b of $$('.stabs button', e)) b.onclick = () => { part = b.dataset.k; e.replaceWith(settings(redraw)); };
  const box = $('.sb', e);
  const seg = (label, key, opts, on) => {
    const r = el(`<div class="set"><span>${esc(label)}</span><div class="seg" role="radiogroup" aria-label="${esc(label)}">${opts.map(([v, x]) => `<button role="radio" data-v="${v}" aria-checked="${S[key] === v}">${esc(x)}</button>`).join('')}</div></div>`);
    for (const b of $$('button', r)) b.onclick = () => { set({ [key]: b.dataset.v }); $$('button', r).forEach(c => c.setAttribute('aria-checked', c === b)); on?.(); };
    box.append(r);
  };
  const tick = (key, label, on) => { const r = el(`<label class="set"><span>${esc(label)}</span><input type="checkbox" ${S[key] ? 'checked' : ''}></label>`); $('input', r).onchange = c => { set({ [key]: c.target.checked }); files.relabel(); on?.(); }; box.append(r); };
  if (part === 'general') {
    seg(t('lang'), 'lang', [['ar', 'العربية'], ['en', 'English']], () => { setLang(S.lang); redraw(); });
    seg(t('theme'), 'theme', [['auto', t('auto')], ['light', t('light')], ['dark', t('dark')]], theme);
    const c = el(`<div class="set"><span>${esc(t('color'))}</span><div class="dots" role="radiogroup" aria-label="${esc(t('color'))}">${COLORS.map(k => `<button role="radio" data-c="${k}" data-color="${k}" aria-checked="${S.color === k}" aria-label="${esc(t(k))}" data-tip="${esc(t(k))}"></button>`).join('')}</div></div>`);
    for (const b of $$('button', c)) b.onclick = () => { set({ color: b.dataset.c }); $$('button', c).forEach(x => x.setAttribute('aria-checked', x === b)); theme(); };
    box.append(c);
    seg(t('atStart'), 'start', [['pc', t('pc')], ['last', t('lastTabs')]]);
  } else if (part === 'files') { tick('foldersFirst', t('foldersFirst')); tick('ext', t('showExt')); tick('hidden', t('hidden')); tick('dirSize', t('dirSize')); tick('colorExp', t('colorExp'), () => icons(Object.keys(S.colors))); tick('askTrash', t('askTrash')); indexRow(box); } else if (part === 'keys') keysPage(box);
  else box.append(el(`<div class="abt">${logo(92)}<div><h2>ToolDeck</h2><p>${esc(t('aboutT'))}</p><p>${esc(t('version', VERSION))}</p><p dir="ltr">© QasimMGM</p></div><p class="os">${esc(t('openSrc'))}: <bdi dir="ltr">Tauri, windows-rs, trash-rs, encoding_rs, memchr, zip, sevenz-rust2, lzma-rust2, tar, flate2, bzip2, zstd (MIT / Apache 2.0 / BSD), UnRAR © Alexander Roshal, PDF.js (Apache 2.0), IBM Plex Sans Arabic (OFL 1.1)</bdi></p></div>`));
  return e;
}
function keysPage(box) {
  box.innerHTML = `<p class="hint">${esc(t('keyHint'))}</p><div class="kl">${Object.keys(DEFAULTS).map(a => `<div class="kr"><span>${esc(t(a))}</span><button data-a="${a}" dir="ltr">${esc(pretty(keyOf(a))) || '—'}</button></div>`).join('')}</div><button class="btn rk">${esc(t('resetKeys'))}</button>`;
  $('.rk', box).onclick = () => { resetKeys(); keysPage(box); files.relabel(); };
  for (const b of $$('[data-a]', box)) b.onclick = () => {
    b.textContent = t('pressKey'); b.classList.add('wait'); b.removeAttribute('dir');
    const end = () => { removeEventListener('keydown', k, true); b.onblur = null; keysPage(box); };
    const k = e => {
      e.preventDefault(); e.stopPropagation();
      if (e.key === 'Escape') return end();
      const c = combo(e); if (!c) return;
      const u = actionFor(c);
      if (u && u !== b.dataset.a) { b.textContent = t('keyUsed', t(u)); return; }
      setKey(b.dataset.a, c); end(); files.relabel();
    };
    addEventListener('keydown', k, true); b.onblur = end; b.focus();
  };
}
/** The only setting of the search: on or off, and what it knows now. */
function indexRow(box) {
  const r = el(`<label class="set two2"><span>${esc(t('index'))}<small>${esc(t('indexT'))}</small><small class="ixs"></small></span><input type="checkbox" ${S.index ? 'checked' : ''}></label>`);
  box.append(r);
  const show = async () => {
    if (!r.isConnected) return;
    let s; try { s = await call('index_status'); } catch { return; }
    $('.ixs', r).textContent = s.on ? s.vols.map(v => t(v.ready ? 'ixReady' : 'ixRead', ltr(v.root.replace(/\\$/, '')), num(v.n))).join(rtl() ? '، ' : ', ') : '';
    $('.ixs', r).title = s.vols.map(v => `${v.root} journal: ${v.journal}, first reading: ${v.read_ms} ms, last update: ${v.last_ms} ms`).join('\n');
    setTimeout(show, 1000);
  };
  $('input', r).onchange = e => { set({ index: e.target.checked }); call('index_on', { on: S.index }).catch(() => {}); };
  setTimeout(show);
}
const dark = matchMedia('(prefers-color-scheme: dark)');
export function theme() { document.documentElement.dataset.theme = S.theme === 'auto' ? (dark.matches ? 'dark' : 'light') : S.theme; document.documentElement.dataset.color = COLORS.includes(S.color) ? S.color : 'blue'; }
dark.onchange = theme;
export { saveNow };
