import { t, count, countOf, errText, rtl } from './i18n.js';
import { $, $$, esc, el, ic, folderSvg, join, parent, base, crumbs, samePath, inside, bytes, nm, ltr, clamp } from './util.js';
import { call, shell, win, pickFolder } from './platform.js';
import { S, save, set } from './store.js';
import { shown } from './keys.js';
import { Pane } from './pane.js';
import { Panel, Look } from './preview.js';
import * as jobs from './jobs.js';
import { COLORS, colorOf, setColor, follow, isFav, addFavs, dropFav, upFav } from './marks.js';
import { isArchive, askCompress, stem } from './archive.js';
import { menu, menuAt, dialog, toast, modal } from './ui.js';

export const tabs = [];
let woke = 0, tools, undos = { n: 0, redo: 0 };
let cur = null, places = [], drives = [], cutSet = new Set(), root, side, mid, panel, bar, look, go;
const pane = () => cur.panes[cur.active];
const other = () => (cur.split ? cur.panes[1 - cur.active] : null);
const visible = () => (cur ? (cur.split ? cur.panes : [cur.panes[cur.active]]) : []);
const everyPane = () => tabs.flatMap(x => x.panes);
export const current = () => cur;

// ---- what a pane needs from this screen
const host = {
  activate(p) { const i = cur.panes.indexOf(p); if (i >= 0 && i !== cur.active) { cur.active = i; woke = performance.now(); marks(); update(); } },
  change(p, what) {
    if (what === 'path') { drawTabs(); markSide(); remember(); }
    if (p === pane()) update(what === 'path');
  },
  open(p, it) { openItem(p, it); },
  isCut: p => cutSet.has(p),
  press, menu: itemMenu,
  sort(k) { set(S.sort === k ? { desc: !S.desc } : { sort: k, desc: k === 'size' || k === 'date' }); rebuild(); },
  viewMenu: b => menuAt(viewList(), b), menuAt,
  restyle: () => widths(),
  after: () => { drawSide(); refreshOthers(); undoState(); },
  slow: p => p.startsWith('\\\\') || /network|optical/.test(drives.find(d => inside(p, d.path))?.kind || ''),
  error: (f, n) => toast((n ? '\u2068' + n + '\u2069: ' : '') + errText(f)),
  async pcData(fresh) { if (fresh) await loadPlaces(); return true; },
  drawPc,
};
function rebuild() { for (const p of everyPane()) { p.drawAddr(); p.drawHead(); p.build(); } if (cur) visible().forEach(p => p.wantSizes()); }
function widths() { const r = document.documentElement.style; r.setProperty('--c1', S.cols.s + 'px'); r.setProperty('--c2', S.cols.t + 'px'); r.setProperty('--c3', S.cols.d + 'px'); }

// ---- screen
export async function init(goSection) {
  go = goSection;
  root = el(`<div id="files"><div class="tb" role="toolbar"></div><div class="fmid"><aside class="side"></aside><i class="grip g1"></i><div class="panes"></div><i class="grip g2"></i></div><footer class="bar"></footer></div>`);
  side = $('.side', root); mid = $('.panes', root); bar = $('.bar', root); tools = $('.tb', root); drawTools();
  panel = new Panel(); $('.fmid', root).append(panel.el);
  widths(); grips();
  jobs.init({ finished, packed });
  await loadPlaces();
  win.onDrop(outside);
  addEventListener('focus', () => { woke = performance.now(); if (root.isConnected) visible().forEach(p => (p.listed ? !p.renaming && p.load(false) : p.load(true))); });
  setInterval(() => { if (root.isConnected && document.hasFocus() && !document.hidden) visible().forEach(p => p.poll()); }, 1500);
  setInterval(async () => { if (root.isConnected && document.hasFocus()) { const a = JSON.stringify(drives); await loadPlaces(); if (a !== JSON.stringify(drives)) visible().forEach(p => !p.listed && p.paint()); } }, 5000);
  return root;
}
async function loadPlaces() {
  try { [places, drives] = await Promise.all([places.length ? places : call('places'), call('drives')]); } catch { /* keep the old ones */ }
  drawSide();
}
export function relabel() { panel.drop(); drawTools(); for (const p of everyPane()) { p.drawTop(); p.drawHead(); p.build(); } drawSide(); drawTabs(); widths(); if (cur) { arrange(); update(true); } }

const driveIcon = d => ({ removable: 'usb', network: 'net', optical: 'optical' })[d.kind] || 'drive';
const driveName = d => (d.label || t(d.kind)) + ' ' + ltr('(' + d.path.replace(/[\\/]$/, '') + ')');
const used = d => (d.total ? Math.round((1 - d.free / d.total) * 100) : 0);
let sideHtml = '';
function drawSide() {
  const row = (path, icon, text, extra = '') => `<button class="sr" data-path="${esc(path)}" ${path ? 'data-drop="dir"' : ''}>${ic(icon, 18)}<span class="st">${text}</span>${extra}</button>`;
  const fav = p => `<button class="sr" data-path="${esc(p)}" data-fav="1" data-drop="dir" data-tip="${esc(p)}">${folderSvg(18, colorOf(p))}<span class="st">${nm(base(p), '')}</span></button>`;
  const h = row('', 'pc', esc(t('pc'))) + `<div class="favs">${S.favs.length ? `<h2>${esc(t('favs'))}</h2>` : ''}${S.favs.map(fav).join('')}<div class="favz" data-drop="fav">${esc(t('favDrop'))}</div></div>` + `<h2>${esc(t('quick'))}</h2>` + places.map(p => row(p.path, p.key, esc(t(p.key)))).join('') + `<h2>${esc(t('drives'))}</h2>` +
    drives.map(d => row(d.path, driveIcon(d), esc(driveName(d)), d.total ? `<span class="sd"><i style="width:${used(d)}%" class="${used(d) > 90 ? 'full' : ''}"></i></span><small>${t('freeOf', bytes(d.free), bytes(d.total))}</small>` : '')).join('');
  if (h === sideHtml) return;
  sideHtml = h; side.innerHTML = h;
  for (const b of $$('.sr', side)) {
    b.onclick = () => { pane().nav(b.dataset.path); pane().list.focus(); };
    b.onauxclick = e => { if (e.button === 1) add(b.dataset.path); };
    b.oncontextmenu = e => placeMenu(e, b.dataset.path, b.onclick, b.dataset.fav);
  }
  markSide();
}
const redraw = () => { drawSide(); everyPane().forEach(p => p.listed && p.build()); panel.drop(); update(true); };
function placeMenu(e, path, open, fav) {
  e.preventDefault(); e.stopPropagation();
  menu([{ t: t('open'), on: open }, { t: t('openTab'), i: 'plus', on: () => add(path) }, cur.split && { t: t('openOther'), i: 'split', on: () => other().nav(path) }, fav && '-', fav && S.favs.indexOf(path) > 0 && { t: t('favUp'), i: 'up', on: () => { upFav(path); drawSide(); } }, fav && { t: t('favDel'), i: 'star', on: () => { dropFav(path); drawSide(); } }, path && '-', path && { t: t('props'), i: 'settings', on: () => sh('properties', [path]) }], e.clientX, e.clientY);
}
function markSide() { if (cur) for (const b of $$('.sr', side)) b.classList.toggle('on', pane().path ? !!b.dataset.path && samePath(b.dataset.path, pane().path) : !b.dataset.path); }

function drawPc(p) {
  p.live.forEach(e => e.remove()); p.live.clear(); p.inn.style.height = '0';
  const old = $('.pcbox', p.list), had = old?.contains(document.activeElement); old?.remove();
  const b = el(`<div class="pcbox"><h2>${esc(t('drives'))}</h2><div class="pcg">${drives.map(d => `<button class="pcd" data-path="${esc(d.path)}" data-drop="dir">${ic(driveIcon(d), 34)}<span><b>${esc(driveName(d))}</b>${d.total ? `<span class="sd"><i style="width:${used(d)}%" class="${used(d) > 90 ? 'full' : ''}"></i></span><small>${t('freeOf', bytes(d.free), bytes(d.total))}</small>` : `<small>${esc(t(d.ready ? d.kind : 'notReadyD'))}</small>`}</span></button>`).join('')}</div>
    <h2>${esc(t('quick'))}</h2><div class="pcg">${places.map(x => `<button class="pcd sm" data-path="${esc(x.path)}" data-drop="dir">${ic(x.key, 26)}<b>${esc(t(x.key))}</b></button>`).join('')}</div></div>`);
  // One click chooses, two open, as with the files.
  const cards = $$('.pcd', b);
  cards.forEach((x, i) => {
    const path = x.dataset.path, open = () => { p.nav(path); p.list.focus(); };
    x.onfocus = x.onclick = () => p.pickPc(path);
    x.ondblclick = open; x.onauxclick = e => { if (e.button === 1) add(path); };
    x.oncontextmenu = e => { p.pickPc(path); placeMenu(e, path, open); };
    x.onkeydown = e => {
      if (e.ctrlKey || e.altKey || e.shiftKey) return;
      const d = { ArrowLeft: rtl() ? 1 : -1, ArrowRight: rtl() ? -1 : 1 }[e.key], r = x.getBoundingClientRect(), v = { ArrowUp: -1, ArrowDown: 1 }[e.key];
      const near = v && cards.map(c => [c, c.getBoundingClientRect()]).filter(([, q]) => (q.top - r.top) * v > 4).sort((a, c) => Math.abs(a[1].top - r.top) - Math.abs(c[1].top - r.top) || Math.abs(a[1].left - r.left) - Math.abs(c[1].left - r.left))[0]?.[0];
      if (e.key === 'Enter') open(); else if (d) cards[i + d]?.focus(); else if (v) near?.focus(); else return;
      e.preventDefault(); e.stopPropagation();
    };
  });
  b.onpointerdown = e => { if (!e.target.closest('.pcd')) p.pickPc(null); };
  p.list.append(b);
  const on = cards.find(x => x.dataset.path === p.pcSel); if (on) { on.classList.add('on'); if (had) on.focus(); }
}

function grips() {
  const [g1, g2] = $$('.grip', root);
  const size = () => { side.style.width = S.side + 'px'; panel.el.style.width = S.pw + 'px'; }; size();
  const grab = (g, key, dir, a, b) => {
    g.onpointerdown = e => { e.preventDefault(); g.setPointerCapture(e.pointerId); const x = e.clientX, w = S[key]; g.onpointermove = m => { S[key] = clamp(w + (m.clientX - x) * dir * (rtl() ? -1 : 1), a, b); size(); }; g.onpointerup = () => { g.onpointermove = null; save(); }; };
    g.ondblclick = () => { set({ [key]: key === 'side' ? 200 : 260 }); size(); };
  };
  grab(g1, 'side', 1, 140, 420); grab(g2, 'pw', -1, 180, 700);
}

// ---- tabs
export function add(path = '', opt = {}) {
  const x = { panes: [new Pane(path, host)], active: 0, split: false, ratio: opt.ratio || 0.5 };
  if (opt.second !== undefined) { x.panes.push(new Pane(opt.second, host)); x.split = true; x.active = opt.active || 0; }
  const i = cur && !opt.last ? tabs.indexOf(cur) + 1 : tabs.length;
  tabs.splice(i, 0, x);
  if (opt.back) { for (const p of x.panes) p.lazy = true; drawTabs(); } else { x.panes.forEach(p => p.load(true)); select(x); }
  return x;
}
export function select(x) {
  cur = x; go?.('files');
  for (const p of x.panes) if (p.lazy) { p.lazy = false; p.load(true); }
  arrange(); drawTabs(); markSide(); panel.drop(); update(true); remember();
  if (!modal()) pane().list.focus();
}
export function closeTab(x = cur) {
  const i = tabs.indexOf(x);
  if (tabs.length === 1) { pane().nav(''); return; }
  tabs.splice(i, 1);
  if (x === cur) select(tabs[Math.min(i, tabs.length - 1)]); else { drawTabs(); remember(); }
}
export const step = d => select(tabs[(tabs.indexOf(cur) + d + tabs.length) % tabs.length]);
const tabName = p => (p.path ? base(p.path) : t('pc'));
export function drawTabs() {
  const box = $('#tabs'), on = root?.isConnected;
  box.innerHTML = '';
  for (const x of tabs) {
    const p = x.panes[x.active], n = tabName(p);
    const e = el(`<div class="tab ${x === cur && on ? 'on' : ''}" role="tab" aria-selected="${x === cur && on}" data-drop="tab" data-t="${tabs.indexOf(x)}">${ic(x.split ? 'split' : p.path ? 'files' : 'pc', 16)}${nm(n, 'tn')}<button class="tx" aria-label="${esc(t('closeTab'))}">${ic('x', 13)}</button></div>`);
    e.dataset.tip = x.split ? x.panes.map(tabName).join(' | ') : p.path || n;
    e.onpointerdown = v => { if (v.button === 0 && !v.target.closest('.tx')) select(x); };
    e.onmousedown = v => { if (v.button === 1) v.preventDefault(); };
    e.onauxclick = v => { if (v.button === 1) closeTab(x); };
    $('.tx', e).onclick = () => closeTab(x);
    e.oncontextmenu = v => { v.preventDefault(); menu([{ t: t('closeTab'), i: 'x', k: shown('closeTab'), on: () => closeTab(x) }, { t: t('closeOthers'), off: tabs.length < 2, on: () => { tabs.splice(0, tabs.length, x); select(x); } }, { t: t('dupTab'), i: 'copy', on: () => add(p.path) }], v.clientX, v.clientY); };
    box.append(e);
  }
  if (cur && on) win.title(tabName(pane()) + ' - ToolDeck');
}
function remember() { S.tabs = tabs.map(x => ({ p: x.panes.map(p => p.path), a: x.active, s: x.split, r: x.ratio, on: x === cur })); save(); }

let counted = [];
function arrange() {
  mid.innerHTML = '';
  const v = visible();
  for (const p of counted) if (!v.includes(p)) p.sizes.want([]);
  counted = v; v.forEach(p => p.wantSizes());
  v.forEach((p, i) => {
    if (i) {
      const g = el('<i class="grip gm"></i>');
      g.onpointerdown = e => { e.preventDefault(); g.setPointerCapture(e.pointerId); const r = mid.getBoundingClientRect(); g.onpointermove = m => { const k = (m.clientX - r.left) / r.width; cur.ratio = clamp(rtl() ? 1 - k : k, 0.2, 0.8); ratio(); }; g.onpointerup = () => { g.onpointermove = null; remember(); }; };
      g.ondblclick = () => { cur.ratio = 0.5; ratio(); remember(); };
      mid.append(g);
    }
    mid.append(p.el);
  });
  // Taken out of the page and back, a list forgets where it was scrolled.
  v.forEach(p => { p.list.scrollTop = p.scrolls[p.path] || 0; p.layout(); p.paint(); });
  ratio(); marks();
}
const ratio = () => cur.panes.forEach((p, i) => (p.el.style.flexGrow = cur.split ? (i ? 1 - cur.ratio : cur.ratio) : 1));
const marks = () => { cur.panes.forEach((p, i) => p.el.classList.toggle('act', cur.split && i === cur.active)); markSide(); drawTabs(); };

export function toggleSplit() {
  if (cur.split) { cur.panes = [pane()]; cur.active = 0; cur.split = false; } else {
    const p = new Pane(pane().path, host); cur.panes = [pane(), p]; cur.active = 0; cur.split = true; p.load(true);
  }
  arrange(); drawTabs(); update(true); remember(); pane().list.focus();
}
export function togglePanel() { set({ preview: !S.preview }); update(true); }

// ---- buttons above the files
const TOOLBAR = [['mkdir', 'mkdirI'], 0, ['undo'], ['redo'], ['refresh'], 0, ['cut', 'cutI'], ['copy', 'copyI'], ['paste', 'pasteI'], 0, ['rename', 'edit'], ['del', 'trash'], 0, ['selectAll', 'all'], ['selectNone', 'noneI'], ['invert', 'inv'], 2, 1, ['split'], ['pane']];
function drawTools() {
  tools.innerHTML = TOOLBAR.map(x => (x === 0 ? '<i class="tsep"></i>' : x === 1 ? '<span class="grow"></span>' : x === 2 ? '<span class="tctx" hidden></span>' : `<button class="ib" data-a="${x[0]}" ${x[0] === 'pane' ? 'data-flip' : ''} data-tip="${esc(t(x[0]))} ${shown(x[0])}" aria-label="${esc(t(x[0]))}">${ic(x[1] || x[0], 19)}</button>`)).join('');
  tools.setAttribute('aria-label', t('files'));
  zone = ''; for (const b of $$('button', tools)) b.onclick = () => run(b.dataset.a);
}
// The coloured part changes with what is selected.
let zone = '';
const allArchives = p => p.selected().length > 0 && p.selected().every(i => !(i.f & 1) && isArchive(i.n));
function drawZone(p) {
  const k = !p.listed || !p.sel.size ? '' : allArchives(p) ? 'zip' : 'any';
  if (k === zone) return;
  zone = k; const e = $('.tctx', tools); e.hidden = !k;
  e.innerHTML = (k === 'zip' ? [['extract', 'extractI'], ['extractMore', 'down']] : k ? [['compress', 'packI']] : []).map(([a, i]) => `<button data-a="${a}" data-tip="${esc(t(a + 'T'))}"${a === 'extractMore' ? ` class="tarr" aria-haspopup="menu" aria-label="${esc(t(a + 'T'))}">${ic(i, 16)}` : `>${ic(i, 18)}<span>${esc(t(a))}</span>`}</button>`).join('');
  for (const b of $$('button', e)) b.onclick = () => run(b.dataset.a);
}
function markTools() {
  drawZone(pane());
  const p = pane(), n = p.sel.size, all = p.vis.length, off = { mkdir: !p.path || !!p.res, undo: !undos.n, redo: !undos.redo, cut: !n, copy: !n, paste: !p.path || !!p.res, rename: n !== 1, del: !n, selectAll: !p.listed || n === all, selectNone: !n, invert: !p.listed || !all };
  for (const b of $$('button', tools)) {
    const a = b.dataset.a; b.disabled = !!off[a];
    if (a === 'split' || a === 'pane') { const on = a === 'split' ? cur.split : S.preview; b.classList.toggle('on', on); b.setAttribute('aria-pressed', on); }
  }
}
async function undoState() { try { undos = await call('undo_info'); } catch { /* keep */ } if (cur) markTools(); }
/** Reads everything on the screen again, and shows that it did. */
async function refresh() {
  const b = $('[data-a=refresh] .ic', tools); b.classList.remove('spin'); void b.getBoundingClientRect(); b.classList.add('spin');
  panel.drop();
  await Promise.all([loadPlaces(), ...visible().map(p => (p.renaming ? null : p.load(!p.listed, true)))]);
  update(true); told = t('refreshed'); drawBar(); clearTimeout(toldT); toldT = setTimeout(() => { told = ''; drawBar(); }, 1600);
}

// ---- lower bar and preview
let told = '', toldT;
let pt;
function update(force) {
  if (!cur) return;
  drawBar(); markTools(); root.classList.toggle('dual', cur.split);
  root.classList.toggle('nopv', !S.preview);
  if (!S.preview) { panel.drop(); return; }
  clearTimeout(pt); const p = pane(); pt = setTimeout(() => { if (p === pane()) panel.update(p, force === true); }, 110);
}
function drawBar() { bar.innerHTML = `<div class="bs">${pane().status()}${told ? ` <span class="told">${esc(told)}</span>` : ''}</div>`; }

// ---- doing things
async function openItem(p, it) {
  const path = join(p.path, it.n);
  if (it.f & 1) return p.nav(path);
  try { await call('open', { path }); } catch (f) { host.error(f, it.n); }
}
async function sh(what, paths, ext) { try { return await shell(what, paths, ext); } catch (f) { host.error(f, base(paths[0])); } }
function setCut(v) { cutSet = new Set(v); everyPane().forEach(p => p.listed && p.live.forEach((e, i) => typeof i === 'number' && p.mark(e, i))); }
async function clip(cut) {
  const v = pane().paths(); if (!v.length) return;
  try { await call('clip_set', { paths: v, cut }); setCut(cut ? v : []); } catch (f) { host.error(f); }
}
async function paste(dir = pane().res ? '' : pane().path) {
  if (!dir) return;
  try {
    const c = await call('clip_get'); if (!c.paths.length) return;
    if (c.cut) { setCut([]); call('clip_clear').catch(() => {}); }
    jobs.start(c.cut ? 'move' : 'copy', c.paths, dir);
  } catch (f) { host.error(f); }
}
const label = v => (v.length === 1 ? '\u2068' + base(v[0]) + '\u2069' : countOf(v.length));
async function remove(forever) {
  const v = pane().paths(); if (!v.length) return;
  if (forever || S.askTrash) {
    const a = await dialog({ title: t(forever ? 'q_del' : 'q_trash', label(v)), body: forever ? `<p>${esc(t('q_delT'))}</p>` : '', buttons: [['cancel', t('cancel'), 'start'], ['ok', t(forever ? 'delForever' : 'del'), forever ? 'main danger' : 'main']] });
    if (a.v !== 'ok') return;
  }
  const p = pane(), i = p.focus;
  p.nextFocus = i;
  jobs.start(forever ? 'delete' : 'trash', v);
}
async function newFolder() {
  const p = pane(); if (!p.path || p.res) return;
  try {
    const x = await call('mkdir', { dir: p.path, name: t('mkdir') });
    if (p.q) p.setFilter('');
    await p.load(false); p.selectNames([base(x)]); refreshOthers(); undoState(); p.rename(base(x));
  } catch (f) { host.error(f); }
}
/** The ways to unpack: here or in a chosen place, as it is or in a folder with the name of the archive. */
function ways(p) {
  const v = p.paths(), q = '\u2068' + stem(base(v[0] || '')) + '\u2069', in1 = k => t(v.length > 1 ? k + 'N' : k, q);
  return [{ t: t('extract'), i: 'extractI', on: () => extract() }, { t: in1('extractIn'), i: 'files', on: () => extract(false, true) }, '-', { t: t('extractTo'), i: 'extractTo', on: () => extract(true) }, { t: in1('extractToIn'), i: 'extractTo', on: () => extract(true, true) }];
}
/** Next to the archive, or in a place that the user chooses; `folder`: with a folder of its own. */
async function extract(choose, folder = false) {
  const p = pane(), v = p.paths(); if (!v.length || !allArchives(p)) return;
  if (choose) { let d; try { d = await pickFolder(p.path || parent(v[0])); } catch (f) { return host.error(f); } if (d) jobs.start('extract', v, d, { folder }); return; }
  const by = new Map(); for (const x of v) by.set(parent(x), [...(by.get(parent(x)) || []), x]);
  for (const [d, list] of by) jobs.start('extract', list, d, { folder });
}
async function compress() {
  const p = pane(), v = p.paths(); if (!p.listed || !v.length) return;
  const a = await askCompress(v, p.res ? parent(v[0]) : p.path, !!(p.selected()[0].f & 1));
  if (a) jobs.start('compress', v, a.dst, a.opts);
}
/** The result is on the screen already, or the message leads to it. */
function packed(j) {
  if (!j.made.length) return;
  const d = parent(j.made[0]), here = visible().some(x => x.path && !x.res && samePath(x.path, d));
  if (!here) toast(t(j.op === 'extract' ? 'extracted' : 'packed', '\u2068' + base(j.made[0]) + '\u2069'), [t('openPlace'), () => pane().nav(d, { select: j.made.map(base) })]);
}
function toOther(op) { const o = other(); if (o?.path) jobs.start(op, pane().paths(), o.path); }
function refreshOthers() { visible().forEach(p => p !== pane() && p.listed && p.load(false)); }

async function finished(j) {
  if (j.moved.length) { follow(j.moved); drawSide(); }
  undoState(); if (panel.dir) panel.drop();
  await Promise.all(visible().map(p => (p.listed && !p.renaming ? p.load(false) : null)));
  const back = j.op === 'undo' || j.op === 'redo';
  if (j.made.length && (j.op === 'copy' || j.op === 'move' || j.op === 'extract' || j.op === 'compress' || back)) {
    const d = parent(j.made[0]), p = visible().find(x => x.path && !x.res && samePath(x.path, d));
    if (p && !(other() && !back && p !== pane())) p.selectNames(j.made.filter(m => samePath(parent(m), d)).map(base));
  }
  const p = pane();
  if ((j.op === 'trash' || j.op === 'delete') && p.nextFocus !== undefined) { const i = p.nextFocus; p.nextFocus = undefined; if (!p.sel.size && p.vis.length) { p.focus = p.anchor = clamp(i, 0, p.vis.length - 1); p.paint(); } }
  loadPlaces();
}

export function run(a) {
  const p = pane();
  const f = {
    back: () => p.go(-1), forward: () => p.go(1), up: () => p.goUp(), refresh, address: () => p.editPath(), filter: () => { p.fin.focus(); p.fin.select(); },
    newTab: () => add(), closeTab: () => closeTab(), nextTab: () => step(1), prevTab: () => step(-1), split: toggleSplit, pane: togglePanel,
    switchPane: () => { if (cur.split) { cur.active = 1 - cur.active; marks(); update(true); pane().list.focus(); } },
    look: () => { if (p.listed && p.focus >= 0 && p.vis[p.focus]) { if (!p.sel.has(p.vis[p.focus].n) || p.sel.size > 1) p.pick(p.focus); look = new Look(p, it => openItem(p, it)); } },
    copy: () => clip(false), cut: () => clip(true), paste: () => paste(), toOther: () => toOther('copy'), moveOther: () => toOther('move'), undo: () => jobs.undo(), redo: () => jobs.redo(),
    rename: () => { if (p.listed && p.focus >= 0 && p.sel.size) p.rename(); }, mkdir: newFolder, del: () => remove(false), delForever: () => remove(true),
    selectAll: () => p.listed && p.all(), selectNone: () => p.clearSel(), invert: () => p.listed && p.invert(), copyPath: () => copyPath(), extract: () => extract(), extractMore: () => menuAt(ways(pane()).slice(1).filter(x => x !== '-'), $('[data-a=extractMore]', tools)), compress, props: () => { const x = p.listed ? p.paths()[0] || p.path : p.pcSel; if (x) sh('properties', [x]); },
    v_details: () => view('details'), v_icons: () => view('icons'), v_thumbs: () => view('thumbs'), hidden: () => { set({ hidden: !S.hidden }); rebuild(); update(); visible().forEach(q => q.res && q.runFind()); },
  }[a];
  if (!f) return false;
  f(); return true;
}
function view(v) { set({ view: v }); rebuild(); const p = pane(); if (p.focus >= 0) p.show(p.focus); }
async function copyPath() {
  const v = pane().paths(), s = (v.length ? v : [pane().path]).join('\r\n');
  try { await call('clip_text', { text: s }); toast(t('copied')); } catch (f) { host.error(f); }
}
const viewList = () => [
  ...['details', 'icons', 'thumbs'].map(v => ({ t: t('v_' + v), sel: S.view === v, k: shown('v_' + v), on: () => view(v) })), '-',
  { t: t('sortBy'), sub: [...['name', 'size', 'type', 'date'].map(k => ({ t: t(k), sel: S.sort === k, on: () => { set({ sort: k }); rebuild(); } })), '-', { t: t('asc'), sel: !S.desc, on: () => { set({ desc: false }); rebuild(); } }, { t: t('desc'), sel: S.desc, on: () => { set({ desc: true }); rebuild(); } }] },
  { t: t('groupBy'), sub: ['none', 'name', 'size', 'type', 'date'].map(k => ({ t: t(k), sel: S.group === k, on: () => { set({ group: k }); rebuild(); } })) }, '-',
  { t: t('showExt'), sel: S.ext, on: () => { set({ ext: !S.ext }); rebuild(); } },
  { t: t('hidden'), sel: S.hidden, k: shown('hidden'), on: () => run('hidden') },
];

function itemMenu(p, e, i) {
  if (!p.listed) return;
  const x = e.clientX, y = e.clientY;
  const win = paths => ({ t: t('winMenu'), i: 'system', on: async () => { await sh('menu', paths, e.shiftKey); visible().forEach(q => q.listed && !q.renaming && q.load(false)); } });
  if (i < 0) {
    p.clearSel();
    if (p.res) return menu([{ t: t('viewBtn'), i: S.view, sub: viewList() }, { t: t('refresh'), i: 'refresh', k: shown('refresh'), on: () => run('refresh') }], x, y);
    return menu([{ t: t('viewBtn'), i: S.view, sub: viewList() }, { t: t('refresh'), i: 'refresh', k: shown('refresh'), on: () => run('refresh') }, '-', { t: t('paste'), i: 'pasteI', k: shown('paste'), on: () => paste(p.path) }, { t: t('mkdir'), i: 'plus', k: shown('mkdir'), on: newFolder }, { t: t('undo'), i: 'undo', k: shown('undo'), off: !undos.n, on: () => jobs.undo() }, { t: t('redo'), i: 'redo', k: shown('redo'), off: !undos.redo, on: () => jobs.redo() }, '-', { t: t('copyPath'), i: 'link', k: shown('copyPath'), on: copyPath }, { t: t('reveal'), i: 'files', on: () => call('reveal', { path: p.path }).catch(f => host.error(f)) }, { t: t('props'), i: 'settings', on: () => sh('properties', [p.path]) }, win([p.path])], x, y);
  }
  if (!p.sel.has(p.vis[i].n)) p.pick(i); else { p.focus = i; p.paint(); }
  const v = p.paths(), one = v.length === 1, it = p.vis[i], dir = one && it.f & 1, o = other(), dirs = p.selected().every(i => (i.f & 9) === 1), faved = v.every(isFav);
  menu([
    one && { t: t('open'), i: dir ? 'files' : 'file', k: 'Enter', on: () => openItem(p, it) },
    p.res && one && { t: t('openPlace'), i: 'files', on: () => p.nav(parent(v[0]), { select: [base(v[0])] }) },
    dir && { t: t('openTab'), i: 'plus', on: () => add(v[0]) }, dir && o && { t: t('openOther'), i: 'split', on: () => o.nav(v[0]) },
    one && !dir && { t: t('openWith'), on: () => sh('open_with', v) }, one && { t: t('look'), i: 'search', k: shown('look'), on: () => run('look') }, '-',
    allArchives(p) && { t: t('extractM'), i: 'extractI', sub: ways(p) }, { t: t('compressD'), i: 'packI', on: compress }, '-',
    { t: t('cut'), i: 'cutI', k: shown('cut'), on: () => clip(true) }, { t: t('copy'), i: 'copyI', k: shown('copy'), on: () => clip(false) }, dir && { t: t('paste'), i: 'pasteI', on: () => paste(v[0]) },
    o?.path && '-', o?.path && { t: t('toOther'), i: 'split', k: shown('toOther'), on: () => toOther('copy') }, o?.path && { t: t('moveOther'), k: shown('moveOther'), on: () => toOther('move') }, '-',
    one && { t: t('rename'), i: 'edit', k: shown('rename'), on: () => p.rename() }, { t: t('del'), i: 'trash', k: shown('del'), on: () => remove(false) }, { t: t('delForever'), k: shown('delForever'), on: () => remove(true) }, '-',
    dirs && { t: t(faved ? 'favDel' : 'favAdd'), i: 'star', on: () => { if (faved) v.forEach(dropFav); else addFavs(v); drawSide(); } },
    S.favs.length && { t: t('sendTo'), i: 'send', sub: [...S.favs.map(p => ({ svg: folderSvg(17, colorOf(p)), html: nm(base(p), ''), t: base(p), on: k => sendTo(p, v, k?.shiftKey) })), '-', { note: t('sendHint') }] },
    dirs && '-', dirs && { note: t('folderColor') }, dirs && { colors: COLORS, sel: v.every(p => colorOf(p) === colorOf(v[0])) ? colorOf(v[0]) || 'yellow' : '', on: c => { setColor(v, c, host.error); redraw(); } }, '-',
    { t: t('copyPath'), i: 'link', k: shown('copyPath'), on: copyPath }, one && { t: t('props'), i: 'settings', k: shown('props'), on: () => sh('properties', v) }, win(v),
  ], x, y);
}

function sendTo(dir, src, move) {
  const v = src.filter(s => !inside(dir, s) && !samePath(parent(s), dir));
  if (v.length) jobs.start(move ? 'move' : 'copy', v, dir); else if (src.some(s => inside(dir, s))) toast(t('e_inside'));
}

// ---- mouse: select, frame, drag
function press(p, e) {
  if (e.target.closest('input,button') || !p.listed) return;
  // A slow second click on the name of the one chosen item starts renaming it.
  const now = performance.now(), i = p.at(e.target), add_ = e.ctrlKey, n0 = i >= 0 ? p.vis[i].n : '';
  const again = i >= 0 && !add_ && !e.shiftKey && p.sel.size === 1 && p.sel.has(n0) && e.target.closest('.nm') && document.activeElement === p.list && now - woke > 400 && now - (p.pickedAt || 0) > 500;
  if (i >= 0) p.pickedAt = now;
  p.list.focus({ preventScroll: true });
  if (e.button === 1) { if (i >= 0 && p.vis[i].f & 1) { e.preventDefault(); add(join(p.path, p.vis[i].n), {}); } return; }
  if (e.button !== 0) return;
  const r = p.list.getBoundingClientRect(), bar_ = p.list.offsetWidth - p.list.clientWidth;
  if (i < 0 && bar_ && (rtl() ? e.clientX < r.left + bar_ : e.clientX > r.right - bar_)) return;
  const solid = i >= 0 && (S.view !== 'details' || e.target.closest('.nm,.fi') || p.sel.has(p.vis[i].n));
  let late = false;
  if (i >= 0) {
    if (e.shiftKey) p.pick(i, { range: true, add: add_ });
    else if (add_) p.pick(i, { add: true });
    else if (p.sel.has(p.vis[i].n)) { late = p.sel.size > 1; p.focus = p.anchor = i; p.paint(); } else p.pick(i);
  } else if (!add_ && !e.shiftKey) p.clearSel();
  const x0 = e.clientX, y0 = e.clientY;
  let mode = null;
  const move = m => {
    if (!mode) { if (Math.hypot(m.clientX - x0, m.clientY - y0) < 5) return; try { p.list.setPointerCapture(e.pointerId); } catch { /* gone */ } mode = solid && p.sel.size ? dragging(p, p.paths()) : frame(p, x0, y0, add_); }
    mode.move(m);
  };
  const stop = m => { off(); if (mode) mode.end(m); else if (late && m.type === 'pointerup') p.pick(i); else if (again) slowRename(p, n0); };
  const key = k => { if (k.key === 'Escape' && mode) { k.preventDefault(); k.stopPropagation(); off(); mode.cancel(); } else mode?.key?.(k); };
  const lost = () => { off(); mode?.cancel(); };
  const off = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', stop); removeEventListener('pointercancel', lost); removeEventListener('keydown', key, true); removeEventListener('keyup', key, true); try { p.list.releasePointerCapture(e.pointerId); } catch { /* gone */ } };
  addEventListener('pointermove', move); addEventListener('pointerup', stop); addEventListener('pointercancel', lost); addEventListener('keydown', key, true); addEventListener('keyup', key, true);
  if (solid) p.letGo = off;
}

function slowRename(p, n) {
  const off = () => { clearTimeout(h); for (const k of WAKE) removeEventListener(k, off, true); };
  const h = setTimeout(() => { off(); if (p.sel.size === 1 && p.sel.has(n) && document.activeElement === p.list && !modal()) p.rename(n); }, 500);
  for (const k of WAKE) addEventListener(k, off, true);
}
const WAKE = ['pointerdown', 'keydown', 'wheel', 'blur'];

function frame(p, x0, y0, keep) {
  const r = p.list.getBoundingClientRect(), sy = p.list.scrollTop, old = keep ? new Set(p.sel) : new Set();
  const box = el('<div class="frame"></div>'); p.inn.append(box);
  let last, h;
  const lay = () => {
    const y1 = y0 - r.top + sy, y2 = clamp(last.clientY, r.top - 40, r.bottom + 40) - r.top + p.list.scrollTop, a = Math.min(y1, y2), b = Math.max(y1, y2);
    const L = Math.min(x0, last.clientX), R = Math.max(x0, last.clientX), ox = p.inn.getBoundingClientRect().left;
    Object.assign(box.style, { top: a + 'px', height: b - a + 'px', left: L - ox + 'px', width: R - L + 'px' });
    const s = new Set(old), grid = S.view !== 'details', ir = p.inn.getBoundingClientRect();
    const f1 = rtl() ? ir.right - R : L - ir.left, f2 = rtl() ? ir.right - L : R - ir.left;
    for (let k = p.rowAt(a); k < p.rows.length && p.off[k] < b; k++) {
      const row = p.rows[k]; if (row.a === undefined) continue;
      for (let i = row.a; i < row.b; i++) {
        if (grid) { const cw = S.view === 'icons' ? 118 : 192, x = (i - row.a) * cw + 8; if (x + cw - 14 < f1 || x > f2) continue; }
        const n = p.vis[i].n; if (old.has(n)) s.delete(n); else s.add(n);
      }
    }
    p.sel = s; p.paint();
  };
  const auto = () => { const d = last.clientY < r.top + 16 ? -14 : last.clientY > r.bottom - 16 ? 14 : 0; if (d) { p.list.scrollTop += d; lay(); } h = requestAnimationFrame(auto); };
  const done = () => { cancelAnimationFrame(h); box.remove(); p.changed(); };
  return { move(m) { last = m; lay(); if (!h) auto(); }, end: done, cancel() { p.sel = old; done(); } };
}

const drive = p => (crumbs(p)[0]?.path || '').toLowerCase();
/** What dropping `src` at this point would do, or null. */
function target(x, y, src, k) {
  const e = document.elementFromPoint(x, y)?.closest('[data-drop]'); if (!e) return null;
  if (e.dataset.drop === 'fav') return { fav: true, mark: e };
  let dir, mark = e, tab;
  if (e.dataset.drop === 'dir') dir = e.dataset.path;
  else if (e.dataset.drop === 'tab') { tab = tabs[+e.dataset.t]; dir = tab?.panes[tab.active].path; } else { const p = visible().find(q => q.list === e); dir = p?.res ? '' : p?.path; mark = p?.el; }
  if (!dir) return tab ? { tab } : null;
  const op = k.ctrl ? 'copy' : k.shift ? 'move' : drive(dir) === drive(src[0]) ? 'move' : 'copy';
  if (src.some(s => inside(dir, s)) || (op === 'move' && src.every(s => samePath(parent(s), dir)))) return { tab };
  return { dir, op, mark, tab };
}
let lit;
function light(e) { if (lit !== e) { lit?.classList.remove('drop'); lit = e; lit?.classList.add('drop'); } }
let hovT, hovA;
function hover(tab) { if (tab === hovA) return; clearTimeout(hovT); hovA = tab; if (tab && tab !== cur) hovT = setTimeout(() => select(tab), 600); }
function scrollNear(x, y) { const l = document.elementFromPoint(x, y)?.closest('.plist'); if (!l) return; const r = l.getBoundingClientRect(); if (y < r.top + 30) l.scrollTop -= 12; else if (y > r.bottom - 30) l.scrollTop += 12; }

function dragging(p, src) {
  const g = el(`<div class="ghost"><b>${src.length === 1 ? nm(base(src[0]), '') : esc(count(src.length))}</b><span class="gt"></span></div>`); document.body.append(g);
  const dirs = p.selected().filter(i => (i.f & 9) === 1).map(i => join(p.path, i.n)).filter(x => !isFav(x));
  document.body.classList.add('drg'); if (dirs.length) document.body.classList.add('drgd');
  let last, now, out = false, h;
  const lay = () => {
    now = target(last.x, last.y, src, last);
    light(now?.dir || now?.fav ? now.mark : null); hover(now?.tab);
    g.style.transform = `translate(${rtl() ? last.x - g.offsetWidth - 10 : last.x + 14}px,${last.y + 14}px)`;
    $('.gt', g).textContent = now?.fav ? t('favAdd') : now?.dir ? t(now.op + 'Here', '\u2068' + base(now.dir) + '\u2069') : '';
  };
  const auto = () => { if (last) scrollNear(last.x, last.y); h = requestAnimationFrame(auto); }; auto();
  const done = () => { cancelAnimationFrame(h); g.remove(); light(null); hover(null); document.body.classList.remove('drg', 'drgd'); };
  return {
    move(m) {
      if (out) return;
      last = { x: m.clientX, y: m.clientY, ctrl: m.ctrlKey, shift: m.shiftKey };
      if (m.clientX < 0 || m.clientY < 0 || m.clientX >= innerWidth || m.clientY >= innerHeight) {
        // Over the edge: Windows takes the files from here to any other program.
        out = true; p.letGo?.(); done();
        sh('drag', src).then(() => visible().forEach(q => q.listed && q.load(false)));
        return;
      }
      lay();
    },
    key(k) { if (last && !out && /Control|Shift/.test(k.key)) { last.ctrl = k.ctrlKey; last.shift = k.shiftKey; lay(); } },
    end() { if (out) return; done(); if (now?.fav) { addFavs(dirs); drawSide(); } else if (now?.dir) jobs.start(now.op, src, now.dir); },
    cancel() { if (!out) done(); },
  };
}

/** Files coming from other programs. */
let inc = [];
async function outside(type, at, paths) {
  if (!root.isConnected || modal()) return;
  if (paths) inc = paths;
  if (type === 'leave') { light(null); hover(null); return; }
  if (!inc.length || !at) return;
  if (type !== 'drop') { const n = target(at.x, at.y, inc, {}); light(n?.dir ? n.mark : null); hover(n?.tab); scrollNear(at.x, at.y); return; }
  const src = inc; inc = []; light(null); hover(null);
  let k = {}; try { k = await call('mods'); } catch { /* none */ }
  const n = target(at.x, at.y, src, k);
  if (n?.dir) jobs.start(n.op, src, n.dir);
}

/** Keys that are not shortcuts: arrows, Enter, typing. */
export function key(e) {
  const p = pane();
  if (e.key === 'Enter' && !e.ctrlKey && !e.altKey) { const v = p.selected(); if (v.length === 1) openItem(p, v[0]); else if (v.length > 1 && v.length <= 15) v.filter(i => !(i.f & 1)).forEach(i => openItem(p, i)); return !!v.length; }
  if (e.key === 'Escape') { if (p.q) p.setFilter(''); else if (cutSet.size) { setCut([]); call('clip_clear').catch(() => {}); } else p.clearSel(); return true; }
  if (p.move(e.key, e)) return true;
  if (p.listed && e.key.length === 1 && e.key !== ' ' && !e.ctrlKey && !e.altKey) { p.typed(e.key); return true; }
  return false;
}
export const lookOpen = () => !!$('#look');

