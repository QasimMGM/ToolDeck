import { t, count, num, errText, rtl, lang } from './i18n.js';
import { $, esc, el, ic, crumbs, parent, base, join, cleanPath, dirOf, kindOf, extOf, typeText, bytes, when, nm, folderSvg, fileSvg, clamp, webImage, backIcon, fwdIcon, chev, samePath, isRoot } from './util.js';
import { call, thumbUrl, iconUrl, fileUrl } from './platform.js';
import { S, save } from './store.js';
import { shown } from './keys.js';
import { Sizes, sizeText } from './sizes.js';
import { colorOf, follow } from './marks.js';
import { Match } from './match.js';
import { pdfHas } from './pdftext.js';

const HEAD = 34;
let paneNo = 0;
const GRID = { icons: { w: 118, h: 112, px: 48 }, thumbs: { w: 192, h: 186, px: 128 } };
let col, colL = '';
const compare = (a, b) => { if (colL !== lang()) { colL = lang(); col = new Intl.Collator([colL, 'en'], { numeric: true, sensitivity: 'base' }); } return col.compare(a, b); };

export class Pane {
  /** host: what the files screen provides: change, open, menu, press, pcData, activate */
  constructor(path, host) {
    this.host = host;
    this.path = path; this.items = []; this.vis = []; this.rows = []; this.off = [0];
    this.sel = new Set(); this.focus = -1; this.anchor = -1; this.hist = [path]; this.hi = 0; this.scrolls = {};
    this.q = ''; this.err = null; this.stamp = 0; this.busy = false; this.seq = 0; this.live = new Map();
    this.no = ++paneNo; this.scope = 'here'; this.res = null; this.fseq = 0; this.back = {};
    this.z = {}; this.sizes = new Sizes((z, done) => this.gotSizes(z, done));
    this.el = el(`<section class="pane" tabindex="-1"><div class="ptop"></div><div class="phead"></div><div class="plist" tabindex="0" data-drop="here"><div class="pin"></div></div></section>`);
    this.top = $('.ptop', this.el); this.head = $('.phead', this.el); this.list = $('.plist', this.el); this.inn = $('.pin', this.el);
    this.list.addEventListener('scroll', () => { this.scrolls[this.path] = this.list.scrollTop; this.paint(); }, { passive: true });
    this.el.addEventListener('pointerdown', () => host.activate(this), true);
    this.list.addEventListener('pointerdown', e => host.press(this, e));
    this.list.addEventListener('dblclick', e => { const i = this.at(e.target); if (i >= 0 && !e.target.closest('input')) host.open(this, this.vis[i]); });
    this.list.addEventListener('contextmenu', e => { if (e.target.closest('input')) return; e.preventDefault(); host.menu(this, e, this.at(e.target)); });
    this.el.addEventListener('mousedown', e => { if (e.button === 3) { e.preventDefault(); this.go(-1); } if (e.button === 4) { e.preventDefault(); this.go(1); } });
    new ResizeObserver(() => { if (this.w !== this.list.clientWidth || this.h !== this.list.clientHeight) { this.layout(); this.paint(); } }).observe(this.list);
    this.drawTop(); this.drawHead();
  }

  /** Is there a list on the screen? On This PC only a search gives one. */
  get listed() { return !!this.path || !!this.res; }

  // ---- top line
  drawTop() {
    this.top.innerHTML = `<button class="ib" data-a="back" data-tip="${esc(t('back'))} ${shown('back')}" aria-label="${esc(t('back'))}">${ic(backIcon(), 18)}</button>
      <button class="ib" data-a="forward" data-tip="${esc(t('forward'))} ${shown('forward')}" aria-label="${esc(t('forward'))}">${ic(fwdIcon(), 18)}</button>
      <button class="ib" data-a="up" data-tip="${esc(t('up'))} ${shown('up')}" aria-label="${esc(t('up'))}">${ic('up', 18)}</button>
      <div class="addr" data-tip=""></div>
      <label class="flt">${ic('search', 16)}<input type="text" placeholder="${esc(t('filterS'))}" aria-label="${esc(t('filter'))}" spellcheck="false"><button class="scp" aria-haspopup="menu"></button><button class="fx" aria-label="${esc(t('clear'))}">${ic('x', 14)}</button></label>
      <button class="btn vb" aria-haspopup="menu"></button>`;
    this.addr = $('.addr', this.top); this.addr.removeAttribute('data-tip');
    this.fin = $('.flt input', this.top);
    this.fin.value = this.q;
    this.fin.oninput = () => this.setFilter(this.fin.value);
    this.fin.onkeydown = e => {
      if (e.key === 'Escape') { this.setFilter(''); this.list.focus(); } else if (e.key === 'Enter' && this.res?.wait) this.setFilter(this.q, true); else if (e.key === 'Enter' || e.key === 'ArrowDown') { this.list.focus(); if (this.vis.length) this.pick(0); } else { e.stopPropagation(); return; }
      e.preventDefault(); e.stopPropagation();
    };
    $('.scp', this.top).onclick = e => { const b = e.currentTarget; this.host.menuAt((this.path ? ['here', 'sub', 'text'] : ['sub', 'text']).map(k => ({ t: this.scopeText(k), sel: this.place() === k, on: () => { this.scope = k; this.fin.focus(); this.setFilter(this.q, true); } })), b); };
    $('.fx', this.top).onclick = () => { this.setFilter(''); this.fin.focus(); };
    $('[data-a=back]', this.top).onclick = () => this.go(-1);
    $('[data-a=forward]', this.top).onclick = () => this.go(1);
    $('[data-a=up]', this.top).onclick = () => this.goUp();
    $('.vb', this.top).onclick = e => this.host.viewMenu(e.currentTarget);
    this.addr.onclick = e => { if (e.target === this.addr || e.target.closest('.rest')) this.editPath(); };
    this.drawAddr();
  }
  drawAddr() {
    const v = this.path ? crumbs(this.path) : [];
    const sep = ic(chev(), 13, 'cs');
    this.addr.innerHTML = `<div class="cr"><button data-go="">${ic('pc', 16)}${v.length ? '' : `<span>${esc(t('pc'))}</span>`}</button>${v.map(c => `${sep}<button data-go="${esc(c.path)}" data-drop="dir" data-path="${esc(c.path)}">${nm(c.name, 'cn')}</button>`).join('')}<span class="rest"></span></div>`;
    for (const b of this.addr.querySelectorAll('button')) b.onclick = () => this.nav(b.dataset.go);
    this.endAddr();
    $('[data-a=back]', this.top).disabled = this.hi === 0;
    $('[data-a=forward]', this.top).disabled = this.hi >= this.hist.length - 1;
    $('[data-a=up]', this.top).disabled = !this.path;
    const vb = $('.vb', this.top);
    vb.innerHTML = ic(S.view, 17) + `<span>${esc(t('v_' + S.view))}</span>`;
    vb.setAttribute('aria-label', t('viewBtn')); vb.dataset.tip = t('viewBtn');
    this.top.classList.toggle('nof', !this.listed);
    this.drawScope();
  }
  /** Where the search looks: this folder, below it too, or inside the files too. */
  place() { return !this.path && this.scope === 'here' ? 'sub' : this.scope; }
  scopeText(k) { return t(k === 'sub' && !this.path ? 'sc_all' : 'sc_' + k); }
  drawScope() {
    $('.flt', this.top).classList.toggle('on', !!this.q);
    const b = $('.scp', this.top), s = this.scopeText(this.place());
    b.innerHTML = `<span>${esc(s)}</span>${ic('down', 13)}`; b.dataset.tip = t('scope'); b.setAttribute('aria-label', t('scope') + ': ' + s);
  }
  /** Keeps the current folder in sight when the path is longer than its box. */
  endAddr() { const cr = $('.cr', this.addr); if (cr) cr.scrollLeft = rtl() ? -1e6 : 1e6; }
  editPath() {
    const i = el(`<input class="ain" dir="ltr" spellcheck="false" aria-label="${esc(t('address'))}">`);
    i.value = this.path; this.addr.innerHTML = ''; this.addr.append(i); i.focus(); i.select();
    let over = false;
    const end = () => { if (!over) { over = true; this.drawAddr(); } };
    i.onblur = end;
    i.onkeydown = async e => {
      e.stopPropagation();
      if (e.key === 'Escape') { end(); this.list.focus(); }
      if (e.key !== 'Enter') return;
      const p = cleanPath(i.value);
      if (!p) { end(); this.nav(''); return; }
      try {
        const s = await call('stat', { path: p });
        end(); this.list.focus();
        if (s.flags & 1) this.nav(p); else { await this.nav(parent(p)); this.selectNames([s.name]); this.host.open(this, { n: s.name, s: s.size, m: s.mtime, f: s.flags }); }
      } catch (f) { i.classList.add('bad'); i.title = errText(f); }
    };
  }
  drawHead() {
    const on = S.view === 'details' && this.listed;
    this.head.style.display = on ? '' : 'none';
    if (!on) return;
    const c = S.cols, h = (k, w) => `<button class="hc" data-k="${k}" ${w ? `style="width:${w}px"` : ''} aria-sort="${S.sort === k ? (S.desc ? 'descending' : 'ascending') : 'none'}"><span>${esc(t(k))}</span>${S.sort === k ? ic(S.desc ? 'down' : 'up', 12) : ''}${w ? '<i class="hg"></i>' : ''}</button>`;
    this.head.innerHTML = h('name') + (this.res ? h('where') : '') + h('size', c.s) + h('type', c.t) + h('date', c.d);
    for (const b of this.head.children) {
      b.onclick = e => { if (!e.target.closest('.hg') && !this.sizing) this.host.sort(b.dataset.k); };
      const g = $('.hg', b); if (!g) continue;
      const key = { size: 's', type: 't', date: 'd' }[b.dataset.k];
      g.onpointerdown = e => {
        e.preventDefault(); e.stopPropagation(); this.sizing = true;
        const x = e.clientX, w = S.cols[key];
        g.setPointerCapture(e.pointerId);
        g.onpointermove = m => { S.cols[key] = clamp(w + (rtl() ? m.clientX - x : x - m.clientX), 60, 320); b.style.width = S.cols[key] + 'px'; this.host.restyle(); };
        g.onpointerup = () => { g.onpointermove = g.onpointerup = null; save(); setTimeout(() => (this.sizing = false)); };
      };
    }
  }

  // ---- going places
  async nav(path, { keep, select } = {}) {
    if (!keep) { this.leave(this.hi); for (const k in this.back) if (k > this.hi) delete this.back[k]; }
    this.dropFind();
    if (!keep) { this.hist = [...this.hist.slice(0, this.hi + 1), path]; this.hi = this.hist.length - 1; }
    this.q = ''; this.fin.value = ''; if (this.scope === 'text') this.scope = 'here';
    this.path = path; this.sel.clear(); this.focus = this.anchor = -1;
    this.items = []; this.err = null; this.z = {}; this.sizes.want([]);
    this.drawAddr(); this.drawHead(); this.host.change(this, 'path');
    await this.load(true);
    if (select) this.selectNames(select);
  }
  go(d) {
    const i = this.hi + d;
    if (i < 0 || i >= this.hist.length) return;
    const from = this.path, old = this.back[i]; this.leave(this.hi); this.hi = i;
    const to = this.hist[i];
    if (old) return this.again(to, old);
    return this.nav(to, { keep: true, select: parent(from) === to && from ? [base(from)] : null });
  }
  /** Results are kept for the way back, so opening one of them does not lose the others. */
  leave(i) { if (this.res && !this.res.wait) this.back[i] = { q: this.q, scope: this.scope, res: { ...this.res, done: true }, items: this.items, sel: [...this.sel] }; else delete this.back[i]; }
  again(path, o) {
    this.dropFind(); this.seq++; this.busy = false;
    this.path = path; this.q = this.fin.value = o.q; this.scope = o.scope; this.res = o.res; this.items = o.items; this.err = null; this.z = {}; this.sizes.want([]);
    this.drawAddr(); this.drawHead(); this.host.change(this, 'path'); this.build(); this.selectNames(o.sel); this.load(false);
  }
  goUp() { if (this.path) { const from = this.path; return this.nav(parent(from), { select: [base(from)] }); } }

  /** fresh: a new folder. again: the user asked for a refresh, so sizes are counted again too. */
  async load(fresh, again) {
    if (this.res) return again || (this.place() === 'sub' && this.res.done && !this.res.slow) ? this.runFind() : this.prune();
    const seq = ++this.seq, path = this.path;
    if (!path) { this.pc = await this.host.pcData(fresh); if (seq === this.seq) { this.items = []; this.build(); this.host.change(this, 'list'); } return; }
    if (fresh) { this.busy = true; this.waitT = setTimeout(() => { if (seq === this.seq && this.busy) this.build(); }, 250); }
    try {
      const l = await call('list', { path });
      if (seq !== this.seq) return;
      const n = l.n.length, v = new Array(n);
      for (let i = 0; i < n; i++) v[i] = { n: l.n[i], s: l.s[i], m: l.m[i], f: l.f[i] };
      this.items = v; this.err = null; this.stamp = l.stamp;
    } catch (f) { if (seq !== this.seq) return; this.items = []; this.err = f; this.stamp = -1; }
    this.busy = false; clearTimeout(this.waitT);
    this.build();
    if (fresh) { this.list.scrollTop = this.scrolls[path] || 0; this.paint(); }
    this.wantSizes(again);
    this.host.change(this, 'list');
  }
  // ---- folder sizes
  wantSizes(again) {
    const on = this.listed && !this.err && S.dirSize && (S.view === 'details' || S.sort === 'size') && !this.host.slow(this.path) && !(this.res && (!this.res.done || this.items.filter(i => i.f & 1).length > 200));
    if (!on) this.z = {};
    this.sizes.want(on ? (this.q ? this.items : this.vis).filter(i => (i.f & 9) === 1).map(i => join(this.path, i.n)) : [], again);
  }
  zOf(it) { return it.f & 1 ? this.z[join(this.path, it.n)] : null; }
  gotSizes(z, done) {
    this.z = z;
    if (this.renaming) return;
    // Rows move to their places once, when everything is known, not while the numbers run.
    if (done && S.sort === 'size') this.build();
    else for (const [i, e] of this.live) { const c = typeof i === 'number' && this.vis[i].f & 1 && $('.c1', e); if (c) this.sizeCell(c, this.vis[i]); }
    if (this.selected().some(i => i.f & 1)) this.host.change(this, 'sizes');
  }
  sizeCell(c, it) { const z = this.zOf(it); c.textContent = sizeText(z); c.classList.toggle('cnt', !!z && !z[4]); }
  /** Asks the disk whether the folder changed; cheap, so it can run often. */
  async poll() {
    if (!this.path || this.res || this.busy || this.renaming || this.polling) return;
    this.polling = true;
    try { const s = await call('stamp', { path: this.path }); if (s !== this.stamp) await this.load(false); } catch { /* next time */ } finally { this.polling = false; }
  }

  // ---- search
  /** now: do not wait for more letters, or for Enter. */
  setFilter(q, now) {
    this.q = q; if (this.fin.value !== q) this.fin.value = q;
    this.drawScope(); clearTimeout(this.ft);
    const k = this.place();
    if (!q.trim() || k === 'here') {
      if (this.res) { this.dropFind(); this.drawScope(); this.items = []; this.showFind(); this.load(true); return; }
      this.build(); this.list.scrollTop = 0; this.host.change(this, 'list');
    } else if (k === 'text' && !now) {
      // Reading files is work, so it starts when the user says so.
      this.dropFind(); this.res = { wait: true }; this.items = []; this.showFind();
    } else this.ft = setTimeout(() => this.runFind(), now ? 0 : 130);
  }
  showFind() {
    this.top.classList.toggle('nof', !this.listed); this.drawHead(); this.build(); this.host.change(this, 'list');
  }
  dropFind() {
    clearTimeout(this.ft); this.fseq++;
    // Reading files is never the starting point; the wish for subfolders is kept.
    if (this.res && !this.q.trim() && this.scope === 'text') this.scope = 'here';
    if (this.res && !this.res.done && !this.res.wait) call('find_stop', { owner: this.no }).catch(() => {});
    this.res = null;
  }
  async runFind() {
    const seq = ++this.fseq, q = this.q, inside = this.place() === 'text', live = () => seq === this.fseq;
    const m = new Match(q), rows = c => c.n.map((n, i) => ({ n, s: c.s[i], m: c.m[i], f: c.f[i] }));
    let r; try { r = await call('find_start', { owner: this.no, root: this.path, q, inside, hidden: S.hidden }); } catch (f) { this.host.error(f); return; }
    if (!live()) return;
    const first = !this.res || this.res.wait || this.res.q !== q;
    ++this.seq; this.busy = false; clearTimeout(this.waitT); this.err = null;
    const res = (this.res = { q, no: r.no, found: 0, pdf: 0, seen: 0, done: false }), pdf = [];
    let from = 0, got = 0, reading = 0, over = false;
    const items = (this.items = []);
    // The engine hands over the PDF files; two are read at a time here.
    const readers = [];
    const reader = async () => {
      reading++;
      while (live() && (pdf.length || !over)) {
        const x = pdf.shift();
        if (!x) { await new Promise(k => setTimeout(k, 120)); continue; }
        if (await pdfHas(fileUrl(join(this.path, x.n), x.m), m, live).catch(() => false) && live()) { items.push(x); res.pdf++; }
      }
      reading--;
    };
    let wait = 120, drawn = -1, at = 0;
    for (;;) {
      const v = rows(r.items), p = rows(r.pdf);
      items.push(...v); from += v.length; got += p.length; pdf.push(...p);
      res.found = r.total; res.seen = r.seen; res.slow = r.slow; over = r.done;
      if (got && !readers.length) readers.push(reader(), reader());
      res.done = over && !reading;
      const n = items.length, now = performance.now();
      if ((n !== drawn || res.done) && !this.renaming && (!at || res.done || now - at > 350)) {
        if (first && !at) { this.showFind(); this.list.scrollTop = 0; } else this.build();
        drawn = n; at = now;
      }
      this.host.change(this, 'find');
      if (res.done) break;
      await new Promise(k => setTimeout(k, wait)); wait = Math.min(400, wait * 1.3);
      if (!live()) return;
      try { r = over ? { ...r, items: { n: [] }, pdf: { n: [] } } : await call('find_poll', { owner: this.no, from, pdf: got }); } catch { return; }
      if (!live() || (!over && r.no !== res.no)) return;
    }
    this.wantSizes(); this.host.change(this, 'list');
  }
  /** Takes away what is no longer there, without searching again. */
  async prune() {
    if (this.res.wait || !this.items.length) return;
    const items = this.items, seq = this.fseq;
    let ok; try { ok = await call('still', { paths: items.map(i => join(this.path, i.n)) }); } catch { return; }
    if (seq !== this.fseq || items !== this.items || this.renaming || !ok.includes(false)) return;
    const gone = ok.filter((x, i) => !x && i < items.length).length;
    for (let i = ok.length - 1; i >= 0; i--) if (!ok[i]) items.splice(i, 1);
    this.res.found = Math.max(0, this.res.found - gone);
    this.build(); this.host.change(this, 'list');
  }

  // ---- order and rows
  build() {
    const q = this.res ? '' : this.q.trim();
    let v = this.items;
    if (!S.hidden) v = v.filter(i => !(i.f & 6));
    this.total = v.length;
    if (q) { const m = new Match(q); v = v.filter(i => m.name(i.n)); }
    else if (S.hidden) v = v.slice();
    const fo = this.vis[this.focus]?.n, an = this.vis[this.anchor]?.n;
    if (S.sort === 'size') for (const i of v) i.z = i.f & 1 ? this.zOf(i)?.[0] || 0 : i.s;
    const byName = this.res ? (a, b) => compare(base(a.n), base(b.n)) || compare(a.n, b.n) : (a, b) => compare(a.n, b.n);
    const key = { name: byName, size: (a, b) => a.z - b.z || byName(a, b), type: (a, b) => compare(extOf(a.n), extOf(b.n)) || byName(a, b), date: (a, b) => a.m - b.m || byName(a, b), where: this.res ? (a, b) => compare(dirOf(a.n), dirOf(b.n)) || byName(a, b) : byName }[S.sort];
    const dir = S.desc ? -1 : 1;
    const g = S.group !== 'none' ? groupers[S.group]() : null;
    if (g) for (const i of v) i.g = g.of(i);
    v.sort((a, b) => (g ? a.g - b.g : 0) || (S.foldersFirst && !(g && S.group === 'name') ? (b.f & 1) - (a.f & 1) : 0) || dir * key(a, b));
    this.vis = v; this.grouper = g;
    this.index = new Map(v.map((i, k) => [i.n, k]));
    for (const n of this.sel) if (!this.index.has(n)) this.sel.delete(n);
    this.focus = this.index.get(fo) ?? Math.min(this.focus, v.length - 1); this.anchor = this.index.get(an) ?? Math.min(this.anchor, v.length - 1);
    this.live.forEach(e => e.remove()); this.live.clear();
    this.layout(); this.paint();
  }
  layout() {
    this.endAddr();
    const wide = (this.w = this.list.clientWidth); this.h = this.list.clientHeight;
    const g = GRID[S.view], v = this.vis, rows = [];
    this.per = g ? Math.max(1, Math.floor((wide - 16) / g.w)) : 1;
    this.rh = g ? g.h : 34;
    let last = null;
    const put = (a, b) => { for (let i = a; i < b; i += this.per) rows.push({ a: i, b: Math.min(b, i + this.per) }); };
    if (this.grouper) {
      let a = 0;
      for (let i = 0; i <= v.length; i++) {
        const k = i < v.length ? v[i].g : null;
        if (k !== last) { if (last !== null) { rows.push({ g: last, n: i - a }); put(a, i); } a = i; last = k; }
      }
    } else put(0, v.length);
    this.rows = rows;
    const off = new Array(rows.length + 1); off[0] = 6;
    for (let i = 0; i < rows.length; i++) off[i + 1] = off[i] + (rows[i].g !== undefined ? HEAD : this.rh);
    this.off = off;
    this.inn.style.height = off[rows.length] + 10 + 'px';
    if (!g) { this.rowOf = null; }
    this.live.forEach(e => e.remove()); this.live.clear();
  }
  rowAt(y) { let a = 0, b = this.rows.length; while (a < b) { const m = (a + b) >> 1; if (this.off[m + 1] <= y) a = m + 1; else b = m; } return a; }
  rowIndex(i) { return this.rows.findIndex(r => r.a !== undefined && i >= r.a && i < r.b); }

  paint() {
    const note = $('.note', this.list); note?.remove();
    this.list.classList.toggle('pch', !this.listed);
    if (!this.listed) { this.host.drawPc(this); return; }
    $('.pcbox', this.list)?.remove();
    if (!this.vis.length) {
      this.live.forEach(e => e.remove()); this.live.clear();
      const m = this.res ? t(this.res.wait ? 'pressEnter' : this.res.done ? 'noMatch' : 'searching') : this.busy ? t('loading') : this.err ? errText(this.err) : this.q && this.total ? t('noMatch') : t('empty');
      this.list.append(el(`<div class="note">${this.err ? ic('warn', 30) : ''}<span>${esc(m)}</span></div>`));
      return;
    }
    const y = this.list.scrollTop, keep = new Set();
    for (let r = this.rowAt(y - 200); r < this.rows.length && this.off[r] < y + this.h + 200; r++) {
      const row = this.rows[r];
      if (row.g !== undefined) {
        const k = 'g' + row.g; keep.add(k);
        if (!this.live.has(k)) { const e = el(`<div class="gh" style="top:${this.off[r]}px"><b>${esc(this.grouper.title(row.g))}</b><span>${num(row.n)}</span></div>`); this.inn.append(e); this.live.set(k, e); }
        continue;
      }
      for (let i = row.a; i < row.b; i++) {
        keep.add(i);
        let e = this.live.get(i);
        if (!e) { e = this.draw(i, this.off[r], i - row.a); this.inn.append(e); this.live.set(i, e); }
        this.mark(e, i);
      }
    }
    for (const [k, e] of this.live) if (!keep.has(k)) { e.remove(); this.live.delete(k); }
  }
  mark(e, i) {
    const it = this.vis[i], on = this.sel.has(it.n);
    e.classList.toggle('on', on); e.classList.toggle('fo', i === this.focus); e.setAttribute('aria-selected', on);
    e.classList.toggle('cut', this.host.isCut(join(this.path, it.n)));
  }
  shownName(it) { const x = extOf(it.n), n = this.res ? base(it.n) : it.n; return !S.ext && x && !(it.f & 1) ? n.slice(0, -x.length - 1) : n; }
  icon(it, px) {
    if (it.f & 1) return `<span class="fi">${folderSvg(px, colorOf(join(this.path, it.n)))}</span>`;
    const p = join(this.path, it.n), own = /^(exe|lnk|ico|url|scr|cur)$/.test(extOf(it.n));
    const src = own ? iconUrl(p, 1, it.m) : iconUrl('x.' + (extOf(it.n) || 'none'));
    return `<span class="fi" style="width:${px}px;height:${px}px"><img draggable="false" src="${esc(src)}" width="${px}" height="${px}" alt=""></span>`;
  }
  draw(i, top, c) {
    const it = this.vis[i], dir = it.f & 1, g = GRID[S.view];
    const attr = `data-i="${i}" role="option" ${dir ? `data-drop="dir" data-path="${esc(join(this.path, it.n))}"` : ''}`;
    const link = it.f & 8 ? ic('link', 11, 'lk') : '', dim = it.f & 6 ? 'dim' : '';
    let e;
    if (!g) {
      e = el(`<div class="row ${dim}" ${attr} style="top:${top}px"><div class="c0">${this.icon(it, 20)}${link}${nm(this.shownName(it))}</div>${this.res ? `<div class="c4"><bdi dir="ltr">${dirOf(it.n).split(/[\\/]/).map(s => `<bdi>${esc(s)}</bdi>`).join('\\')}</bdi></div>` : ''}<div class="c1">${dir ? '' : bytes(it.s)}</div><div class="c2">${esc(typeText(it))}</div><div class="c3">${esc(when(it.m))}</div></div>`);
    } else {
      const big = !dir && (S.view === 'thumbs' || kindOf(it.n) === 'image');
      const pic = big ? `<span class="fi big" style="height:${g.px}px"><img draggable="false" class="th" src="${esc(thumbUrl(join(this.path, it.n), Math.round(g.px * Math.max(1, devicePixelRatio)), it.m))}" alt=""></span>` : this.icon(it, g.px);
      const x = c * g.w + (this.w - 16 - this.per * g.w) / 2 * 0 + 8;
      e = el(`<div class="cell ${dim}" ${attr} style="top:${top}px;inset-inline-start:${x}px;width:${g.w - 6}px;height:${g.h - 6}px"><div class="pic" style="height:${g.px + 8}px">${pic}${link}</div>${nm(this.shownName(it), 'nm two')}</div>`);
    }
    if (!g && dir) this.sizeCell($('.c1', e), it);
    if (this.res) (g ? e : $('.c4', e)).dataset.tip = join(this.path, dirOf(it.n)) || it.n;
    const img = $('img', e);
    if (img) img.onerror = () => {
      if (img.classList.contains('th') && webImage(it.n) && it.s < 25e6 && !img.dataset.f) { img.dataset.f = 1; img.src = fileUrl(join(this.path, it.n), it.m); return; }
      const px = g ? g.px : 20; img.parentNode.innerHTML = fileSvg(Math.min(px, 64));
    };
    return e;
  }

  // ---- selection
  at(target) { const e = target.closest?.('[data-i]'); return e ? +e.dataset.i : -1; }
  selected() { return this.vis.filter(i => this.sel.has(i.n)); }
  paths() { return this.selected().map(i => join(this.path, i.n)); }
  changed() { this.paint(); this.host.change(this, 'sel'); }
  pick(i, { add, range } = {}) {
    if (i < 0 || !this.vis.length) return;
    i = clamp(i, 0, this.vis.length - 1);
    if (range) {
      const a = this.anchor < 0 ? 0 : this.anchor;
      if (!add) this.sel.clear();
      for (let k = Math.min(a, i); k <= Math.max(a, i); k++) this.sel.add(this.vis[k].n);
    } else {
      const n = this.vis[i].n;
      if (add) { if (this.sel.has(n)) this.sel.delete(n); else this.sel.add(n); } else { this.sel.clear(); this.sel.add(n); }
      this.anchor = i;
    }
    this.focus = i; this.show(i); this.changed();
  }
  /** The card (drive or folder) chosen on the This PC page. */
  pickPc(path) { this.pcSel = path; for (const b of this.list.querySelectorAll('.pcd')) b.classList.toggle('on', b.dataset.path === path); }
  clearSel() { if (this.sel.size) { this.sel.clear(); this.changed(); } }
  selectNames(names) {
    this.sel.clear();
    let f = -1;
    for (const n of names) { const i = this.index?.get(n); if (i !== undefined) { this.sel.add(n); if (f < 0 || i < f) f = i; } }
    if (f >= 0) { this.focus = this.anchor = f; this.show(f); }
    this.changed();
  }
  all() { this.vis.forEach(i => this.sel.add(i.n)); this.changed(); }
  invert() { this.vis.forEach(i => (this.sel.has(i.n) ? this.sel.delete(i.n) : this.sel.add(i.n))); this.changed(); }
  show(i) {
    const r = this.rowIndex(i); if (r < 0) return;
    const a = this.off[r], b = this.off[r + 1], y = this.list.scrollTop;
    if (a < y) this.list.scrollTop = r <= 1 ? 0 : a - 4; else if (b > y + this.h) this.list.scrollTop = b - this.h + 6;
  }
  move(key, e) {
    if (!this.listed || !this.vis.length) return false;
    const grid = this.per > 1 || S.view !== 'details';
    const next = rtl() ? 'ArrowLeft' : 'ArrowRight', prev = rtl() ? 'ArrowRight' : 'ArrowLeft';
    let i = this.focus;
    const page = Math.max(1, Math.floor(this.h / this.rh) - 1) * this.per;
    if (key === 'Home') i = 0; else if (key === 'End') i = this.vis.length - 1;
    else if (key === 'PageDown') i = Math.min(this.vis.length - 1, i + page); else if (key === 'PageUp') i = Math.max(0, i - page);
    else if (key === 'ArrowDown' || key === 'ArrowUp') i = this.vert(key === 'ArrowDown' ? 1 : -1);
    else if (grid && key === next) i++; else if (grid && key === prev) i--; else return false;
    if (this.focus < 0) i = 0;
    i = clamp(i, 0, this.vis.length - 1);
    if (e.ctrlKey && !e.shiftKey) { this.focus = i; this.show(i); this.paint(); } else this.pick(i, { range: e.shiftKey, add: e.ctrlKey && e.shiftKey });
    return true;
  }
  vert(d) {
    if (this.focus < 0) return 0;
    let r = this.rowIndex(this.focus); const c = this.focus - this.rows[r].a;
    do r += d; while (this.rows[r] && this.rows[r].a === undefined);
    return this.rows[r] ? Math.min(this.rows[r].b - 1, this.rows[r].a + c) : this.focus;
  }
  /** Typing letters jumps to the name that starts with them. */
  typed(ch) {
    const now = Date.now();
    this.ty = now - (this.tyT || 0) < 900 ? this.ty + ch : ch; this.tyT = now;
    const q = this.ty.toLowerCase(), one = [...q].every(c => c === q[0]), s = one ? q[0] : q;
    const n = this.vis.length, from = one || q.length === 1 ? this.focus + 1 : Math.max(0, this.focus);
    for (let k = 0; k < n; k++) { const i = (from + k) % n; if ((this.res ? base(this.vis[i].n) : this.vis[i].n).toLowerCase().startsWith(s)) { this.pick(i); return; } }
  }

  // ---- renaming in place
  rename(name) {
    const i = name !== undefined ? this.index.get(name) : this.focus;
    if (i === undefined || i < 0 || this.renaming) return;
    this.pick(i); const e = this.live.get(i); if (!e) return;
    const it = this.vis[i], full = join(this.path, it.n), old = this.res ? base(it.n) : it.n, x = it.f & 1 ? '' : extOf(old), hid = !S.ext && x ? old.slice(-x.length - 1) : '', lab = $('.nm', e);
    const inp = el(`<input class="rn" dir="auto" spellcheck="false" aria-label="${esc(t('rename'))}">`);
    // With extensions hidden the box shows the name alone, and the extension stays as it is.
    inp.value = hid ? old.slice(0, -hid.length) : old; lab.replaceWith(inp); this.renaming = true; e.classList.add('rnm');
    inp.focus();
    inp.setSelectionRange(0, x ? old.length - x.length - 1 : old.length);
    let over = false;
    const end = async ok => {
      if (over) return; over = true;
      let v = inp.value.trim();
      if (v && hid && !v.toLowerCase().endsWith(hid.toLowerCase())) v += hid;
      if (ok && v && v !== old) {
        try { await call('rename', { path: full, name: v }).then(to => it.f & 1 && follow([[full, to]])); this.renaming = false;
          if (this.res) { this.sel.clear(); it.n = it.n.slice(0, it.n.length - old.length) + v; this.build(); this.selectNames([it.n]); this.host.after(); this.list.focus(); return; }
          await this.load(false); this.selectNames([v]); this.host.after(); this.list.focus(); return; } catch (f) { this.host.error(f, old); }
      }
      this.renaming = false; this.build(); this.list.focus();
    };
    inp.onkeydown = k => { k.stopPropagation(); if (k.key === 'Enter') { k.preventDefault(); end(true); } if (k.key === 'Escape') { k.preventDefault(); end(false); } };
    inp.onblur = () => end(true);
    inp.onpointerdown = k => k.stopPropagation();
  }
  status() {
    if (!this.listed) return '';
    const n = this.sel.size;
    if (n) { const v = this.selected(), files = v.filter(i => !(i.f & 1)), z = v.map(i => this.zOf(i)), all = v.every((i, k) => !(i.f & 1) || z[k]?.[4]), s = files.reduce((a, i) => a + i.s, 0) + (all ? z.reduce((a, k) => a + (k?.[0] || 0), 0) : 0); return `<b>${esc(t('selN', count(n)))}</b>${files.length || all ? ` <span>${bytes(s)}</span>` : ''}`; }
    if (this.res) {
      if (this.res.wait) return '';
const k = this.items.length, sum = this.res.found + this.res.pdf;
      return esc(t('results', num(sum))) + (sum > k ? ` <span>${esc(t('firstN', num(k)))}</span>` : '') + (this.res.done ? '' : ` <span>${esc(t('searching'))} ${num(this.res.seen)}</span>`);
    }
    return this.q ? esc(t('filtered', num(this.vis.length), count(this.total))) : esc(count(this.vis.length));
  }
}

const groupers = {
  type: () => { const m = new Map(), names = []; return { of: i => { const k = typeText(i); if (!m.has(k)) { m.set(k, i.f & 1 ? 0 : m.size + 1); names[m.get(k)] = k; } return m.get(k); }, title: g => names[g] }; },
  date: () => {
    const d = new Date(), day = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime(), mo = new Date(d.getFullYear(), d.getMonth(), 1).getTime(), y = new Date(d.getFullYear(), 0, 1).getTime();
    return { of: i => (i.m >= day ? 0 : i.m >= day - 864e5 ? 1 : i.m >= day - 6 * 864e5 ? 2 : i.m >= mo ? 3 : i.m >= y ? 4 : 5), title: g => t(['g_today', 'g_yest', 'g_week', 'g_month', 'g_year', 'g_old'][g]) };
  },
  size: () => ({ of: i => (i.f & 1 ? 0 : i.s === 0 ? 1 : i.s < 1048576 ? 2 : i.s < 104857600 ? 3 : i.s < 1073741824 ? 4 : 5), title: g => t(['folder', 'g_s0', 'g_s1', 'g_s2', 'g_s3', 'g_s4'][g]) }),
  name: () => { const m = new Map(), v = []; const f = i => { const c = base(i.n)[0].toUpperCase(); return /[0-9]/.test(c) ? '0-9' : /\p{L}/u.test(c) ? c.replace(/[أإآٱ]/, 'ا') : '#'; }; return { of: i => { const c = f(i); if (!m.has(c)) { m.set(c, c === '#' ? 0 : c === '0-9' ? 1 : c.codePointAt(0)); v[m.get(c)] = c; } return m.get(c); }, title: g => v[g] }; },
};
export { isRoot, samePath };
