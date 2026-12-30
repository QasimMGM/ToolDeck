import { t, setLang } from './i18n.js';
import { $, $$, esc, el, ic, logo } from './util.js';
import { win, startPath, call } from './platform.js';
import * as store from './store.js';
import { actionFor, combo, shown } from './keys.js';
import * as files from './files.js';
import * as pages from './pages.js';
import * as jobs from './jobs.js';
import { menuOpen, menuKey, modal, dialog, toast, tipped } from './ui.js';

const RAIL = ['home', 'files', 'tools', 'space', 'system', 'protect'];
let sec = '', before = 'files', fileRoot;

function go(s) {
  if (s === sec) return;
  if (sec && sec !== 'settings') before = sec;
  sec = s;
  $('#main').replaceChildren(s === 'files' ? fileRoot : s === 'home' ? pages.home(openFiles) : s === 'settings' ? pages.settings(redraw) : pages.section(s));
  for (const b of $$('#rail button')) b.setAttribute('aria-current', b.dataset.s === s ? 'page' : 'false');
  if (s !== 'files') { files.drawTabs(); win.title(t(s) + ' - ToolDeck'); }
}
/** The settings button works both ways: the second press returns to where you were. */
const settings = () => (sec !== 'settings' ? go('settings') : before === 'files' ? openFiles() : go(before));
const openFiles = () => files.select(files.current());
function chrome() {
  $('#rail').innerHTML = RAIL.map(s => `<button data-s="${s}" aria-current="${s === sec ? 'page' : 'false'}">${ic(s, 22)}<span>${esc(t(s))}</span></button>`).join('') + `<span class="grow"></span><button data-s="settings" aria-current="${sec === 'settings' ? 'page' : 'false'}">${ic('settings', 22)}<span>${esc(t('settings'))}</span></button>`;
  for (const b of $$('#rail button')) b.onclick = () => (b.dataset.s === 'files' ? openFiles() : b.dataset.s === 'settings' ? settings() : go(b.dataset.s));
  $('#logo').innerHTML = logo(23);
  $('#newtab').innerHTML = ic('plus', 17); tipped($('#newtab'), t('newTab') + ' ' + shown('newTab')); $('#newtab').onclick = () => files.add();
  $('#wmin').innerHTML = ic('min', 16); $('#wclose').innerHTML = ic('x', 16);
  $('#wmin').setAttribute('aria-label', t('min')); $('#wmax').setAttribute('aria-label', t('max')); $('#wclose').setAttribute('aria-label', t('close'));
}
function redraw() { chrome(); files.relabel(); const s = sec; sec = ''; go(s); }

async function start() {
  await store.load(() => toast(t('saveFail')));
  const S = store.S;
  setLang(S.lang); pages.theme(); chrome();
  $('#wmin').onclick = win.min; $('#wmax').onclick = win.max; $('#wclose').onclick = win.close;
  for (const d of $$('[data-drag]')) { d.onmousedown = e => { if (e.button === 0 && e.detail === 1) win.drag(); }; d.ondblclick = win.max; }

  fileRoot = await files.init(go);
  const from = await startPath();
  const old = S.start === 'last' && Array.isArray(S.tabs) ? S.tabs.filter(x => x?.p?.length) : [];
  let on = null;
  for (const x of old) { const y = files.add(x.p[0], { back: true, last: true, second: x.s ? x.p[1] : undefined, active: x.a, ratio: x.r }); if (x.on) on = y; }
  if (from || !old.length) files.add(from || '', { last: true }); else files.select(on || files.tabs[0]);

  const size = async () => {
    const m = await win.isMax(); $('#wmax').innerHTML = ic(m ? 'unmax' : 'max', 16);
    store.set({ win: m ? { ...(store.S.win || { w: 1280, h: 800 }), max: true } : { w: innerWidth, h: innerHeight, max: false } });
  };
  try { await win.restore(S.win); } catch { /* the normal size is fine */ }
  await size(); win.onResize(size);
  win.onClose(async e => {
    e.preventDefault();
    if (jobs.running()) { const a = await dialog({ title: t('q_exit'), body: `<p>${esc(t('q_exitT'))}</p>`, buttons: [['close', t('exitNow'), 'start danger'], ['cancel', t('stay'), 'main']] }); if (a.v !== 'close') return; }
    await store.saveNow(); win.destroy();
  });
  win.show();
  setTimeout(() => call('index_on', { on: S.index }).catch(() => {}), 1200);
}

addEventListener('keydown', e => {
  if (menuOpen()) return menuKey(e);
  const typing = e.target.closest?.('input,textarea'), c = combo(e), a = actionFor(c);
  // Browser habits that have no place in a program.
  if (/^(F3|F5|F7|Ctrl\+(KeyR|KeyP|KeyF|KeyG|KeyJ|KeyU|KeyS|KeyO|KeyN|KeyT|KeyW|Shift\+KeyR|Shift\+KeyI|Equal|Minus|Digit0|Tab|Shift\+Tab))$/.test(c)) e.preventDefault();
  if (modal()) return;
  if (typing && !/^(newTab|closeTab|nextTab|prevTab|refresh)$/.test(a || '')) return;
  if (a === 'settings') { e.preventDefault(); settings(); return; }
  if (sec !== 'files') { if (/^(newTab|closeTab|nextTab|prevTab)$/.test(a || '')) { e.preventDefault(); a === 'newTab' ? files.add() : openFiles(); } return; }
  if (a) {
    // Tab moves to the other pane only when there is one and the list has the focus.
    if (a === 'switchPane' && (!files.current().split || !e.target.closest('.plist'))) return;
    if (a === 'look' && e.target.closest('button')) return;
    e.preventDefault(); files.run(a); return;
  }
  if (e.target.closest('button') && /^(Enter| )$/.test(e.key)) return;
  if (files.key(e)) e.preventDefault();
});
addEventListener('contextmenu', e => { if (!e.target.closest('input,textarea')) e.preventDefault(); });
addEventListener('wheel', e => { if (e.ctrlKey) e.preventDefault(); }, { passive: false });
addEventListener('dragstart', e => e.preventDefault());
start();
export { el };
