import { t, errText } from './i18n.js';
import { $, base, esc, el, ic, bytes, when, typeText, kindOf, extOf, nm, webImage, webVideo, webAudio, isText, isOffice, folderSvg, fileSvg, clock, ltr, backIcon, fwdIcon } from './util.js';
import { movable } from './ui.js';
import { call, fileUrl, thumbUrl } from './platform.js';
import { Sizes, sizeText } from './sizes.js';
import { colorOf } from './marks.js';
import { font } from './fonts.js';
import { isArchive, contents } from './archive.js';

let pdfjs;
export async function pdfLib() {
  if (!pdfjs) {
    pdfjs = await import('../vendor/pdfjs/pdf.min.mjs');
    pdfjs.GlobalWorkerOptions.workerSrc = new URL('../vendor/pdfjs/pdf.worker.min.mjs', import.meta.url).href;
  }
  return pdfjs;
}

/** Draws a file into `box`. `info(key, text)` receives what is learnt on the way (size, pages...). Returns a cleaner. */
export function show(box, path, it, { big = false, info = () => {} } = {}) {
  let dead = false, clean = () => {};
  const put = e => { if (!dead) { box.innerHTML = ''; box.append(e); } return e; };
  const thumb = () => {
    const i = el(`<img class="pth" draggable="false" alt="" src="${esc(thumbUrl(path, big ? 768 : 384, it.m))}">`);
    i.onerror = () => put(el(`<div class="pno">${fileSvg(96)}</div>`));
    put(i);
  };
  const say = (text, icon = fileSvg(big ? 96 : 72)) => put(el(`<div class="pno">${icon}<span>${esc(text)}</span></div>`));
  if (it.f & 1) {
    put(el(`<div class="pno">${folderSvg(big ? 160 : 96, colorOf(path))}</div>`));
    if (!(it.f & 8)) {
      const s = new Sizes(z => { z = z[path]; if (z && !dead) { const n = i => ltr(z[i].toLocaleString('en-US') + (z[4] ? '' : '…')); info('size', sizeText(z) + (z[4] ? '' : '…')); info('filesN', n(1)); info('dirsN', n(2)); } });
      s.want([path]); clean = () => s.want([]);
    }
  }
  else if (kindOf(it.n) === 'font') font(box, path, it, big, info, () => dead, thumb);
  else if (isArchive(it.n)) contents(box, path, info, () => dead, say);
  else if (isOffice(it.n)) {
    say(t('officeWait'));
    // Office starts only when the user stays on the file.
    const h = setTimeout(async () => {
      try {
        const p = await call('office_pdf', { path });
        if (!dead) clean = pdf(box, p, it, big, info, () => dead);
      } catch (f) { if (!dead) { say(errText(f)); if (f?.code === 'previewfail' && f.detail) $('.pno', box).append(el(`<small dir="auto">${esc(f.detail)}</small>`)); } }
    }, big ? 150 : 700);
    clean = () => clearTimeout(h);
  } else if (webImage(it.n)) {
    const i = el(`<img class="pimg" draggable="false" alt="" src="${esc(fileUrl(path, it.m))}">`);
    i.onload = () => info('dims', ltr(`${i.naturalWidth} × ${i.naturalHeight}`));
    i.onerror = thumb;
    put(i);
    if (big) clean = zoomable(box, i);
  } else if (webVideo(it.n) || webAudio(it.n)) {
    const v = webVideo(it.n), m = el(v ? `<video controls ${big ? 'autoplay' : ''} preload="metadata"></video>` : `<audio controls ${big ? 'autoplay' : ''} preload="metadata"></audio>`);
    m.src = fileUrl(path, it.m);
    m.onloadedmetadata = () => { if (isFinite(m.duration)) info('length', ltr(clock(m.duration))); if (v && m.videoWidth) info('dims', ltr(`${m.videoWidth} × ${m.videoHeight}`)); };
    m.onerror = () => { if (!dead) { clean(); thumb(); } };
    const w = el(`<div class="pmed ${v ? '' : 'au'}">${v ? '' : ic('music', 56)}</div>`); w.append(m); put(w);
    clean = () => { m.onerror = null; m.pause(); m.removeAttribute('src'); m.load(); };
  } else if (extOf(it.n) === 'pdf') clean = pdf(box, path, it, big, info, () => dead);
  else if (isText(it.n)) {
    call('read_text', { path }).then(r => {
      if (dead) return;
      if (r.binary) return thumb();
      const text = big ? r.text : r.text.slice(0, 20000);
      const p = el(`<pre class="ptx ${kindOf(it.n) === 'code' ? 'code' : ''}" tabindex="0"></pre>`); p.textContent = text;
      if (kindOf(it.n) === 'code') p.dir = 'ltr';
      put(p);
      if (r.cut && big) box.append(el(`<div class="pcut">${esc(t('textCut'))}</div>`));
    }).catch(f => { if (!dead) put(el(`<div class="pno">${esc(errText(f))}</div>`)); });
  } else thumb();
  return () => { dead = true; clean(); };
}

function pdf(box, path, it, big, info, isDead) {
  let doc, task, page = 1, job, ro;
  const w = el(`<div class="ppdf"><div class="pcv"><canvas></canvas></div><div class="pbar"><button class="ib" aria-label="${esc(t('prevPage'))}">${ic(backIcon(), 16)}</button><span></span><button class="ib" aria-label="${esc(t('nextPage'))}">${ic(fwdIcon(), 16)}</button></div></div>`);
  const [pb, nb] = w.querySelectorAll('button'), lab = $('.pbar span', w), hold = $('.pcv', w);
  w.style.visibility = 'hidden';
  box.innerHTML = ''; box.append(w);
  const draw = async () => {
    const pg = await doc.getPage(page);
    if (isDead()) return;
    lab.textContent = ltr(`${page} / ${doc.numPages}`); pb.disabled = page === 1; nb.disabled = page === doc.numPages;
    const v = pg.getViewport({ scale: 1 }), W = hold.clientWidth - 16, H = hold.clientHeight - 16;
    const s = big ? Math.max(Math.min(W / v.width, H / v.height), Math.min(1.35, W / v.width)) : Math.min(W / v.width, H / v.height);
    const k = Math.min(3, devicePixelRatio || 1), vp = pg.getViewport({ scale: s * k });
    // A new canvas each time: the old page stays visible until the new one is complete.
    const c = document.createElement('canvas'); c.width = vp.width; c.height = vp.height; c.style.width = vp.width / k + 'px'; c.style.height = vp.height / k + 'px';
    job?.cancel();
    job = pg.render({ canvas: c, viewport: vp });
    try { await job.promise; } catch (e) { if (e?.name === 'RenderingCancelledException') return; throw e; }
    if (isDead()) return;
    hold.replaceChildren(c); hold.scrollTop = 0; w.style.visibility = '';
  };
  const go = d => { const n = page + d; if (doc && n >= 1 && n <= doc.numPages) { page = n; draw(); } };
  pb.onclick = () => go(-1); nb.onclick = () => go(1);
  hold.addEventListener('wheel', e => {
    const end = e.deltaY > 0 ? hold.scrollTop + hold.clientHeight >= hold.scrollHeight - 2 : hold.scrollTop <= 1;
    if (end && !hold.lock) { hold.lock = true; setTimeout(() => (hold.lock = false), 180); go(Math.sign(e.deltaY)); }
  }, { passive: true });
  (async () => {
    try {
      const lib = await pdfLib(); if (isDead()) return;
      const V = new URL('../vendor/pdfjs/', import.meta.url).href;
      task = lib.getDocument({ url: fileUrl(path, it.m), standardFontDataUrl: V + 'standard_fonts/', wasmUrl: V + 'wasm/', iccUrl: V + 'iccs/', isEvalSupported: false });
      doc = await task.promise; if (isDead()) return;
      info('pages', ltr(String(doc.numPages)));
      await draw();
      let first = true;
      ro = new ResizeObserver(() => { if (first) { first = false; return; } clearTimeout(hold.rt); hold.rt = setTimeout(draw, 120); }); ro.observe(hold);
    } catch (e) { if (!isDead()) { console.warn(e); box.innerHTML = `<div class="pno">${ic('warn', 30)}<span>${esc(t(e?.name === 'PasswordException' ? 'pdfLock' : 'pdfBad'))}</span></div>`; } }
  })();
  return () => { ro?.disconnect(); job?.cancel(); task?.destroy(); };
}

function zoomable(box, img) {
  let z = 1, x = 0, y = 0;
  const put = () => { img.style.transform = z === 1 ? '' : `translate(${x}px,${y}px) scale(${z})`; box.classList.toggle('zoomed', z > 1); };
  const wheel = e => {
    e.preventDefault();
    const r = box.getBoundingClientRect(), cx = e.clientX - r.left - r.width / 2, cy = e.clientY - r.top - r.height / 2;
    const n = Math.min(12, Math.max(1, z * (e.deltaY < 0 ? 1.2 : 1 / 1.2)));
    x = cx - ((cx - x) * n) / z; y = cy - ((cy - y) * n) / z; z = n; if (z === 1) x = y = 0; put();
  };
  const down = e => { if (z === 1) return; const sx = e.clientX - x, sy = e.clientY - y; box.setPointerCapture(e.pointerId); box.onpointermove = m => { x = m.clientX - sx; y = m.clientY - sy; put(); }; box.onpointerup = () => (box.onpointermove = null); };
  box.addEventListener('wheel', wheel, { passive: false }); box.addEventListener('pointerdown', down);
  return () => { box.removeEventListener('wheel', wheel); box.removeEventListener('pointerdown', down); box.onpointermove = null; };
}

// ---- side panel
export class Panel {
  constructor() { this.el = el('<aside class="pvw"></aside>'); this.key = ''; this.clean = () => {}; }
  drop() { this.clean(); this.clean = () => {}; this.key = ''; this.dir = false; }
  update(pane, force) {
    const v = pane.listed ? pane.selected() : [];
    const key = v.length === 1 ? pane.path + '|' + v[0].n + '|' + v[0].m + v[0].s : 'n' + v.length + (v.length ? v.reduce((a, i) => a + i.s, 0) : '');
    if (key === this.key && !force) return;
    this.drop(); this.key = key;
    if (v.length !== 1) {
      const s = v.reduce((a, i) => a + i.s, 0);
      this.el.innerHTML = `<div class="pbox"><div class="pno">${v.length ? fileSvg(80) : ic('files', 48)}</div></div>` + (v.length ? `<div class="pn">${pane.status()}</div>` : `<div class="ph">${esc(t('noSel'))}</div>`);
      return;
    }
    const it = v[0], path = pane.paths()[0]; this.dir = !!(it.f & 1);
    this.el.innerHTML = `<div class="pbox"></div><div class="pn">${nm(base(it.n), '')}</div><dl></dl>${it.f & 1 ? '' : `<div class="ph">${esc(t('spaceHint'))}</div>`}`;
    const dl = $('dl', this.el), rows = {}, add = (k, x) => { if (rows[k]) rows[k].innerHTML = x; else { const r = el(`<div><dt>${esc(t(k))}</dt><dd>${x}</dd></div>`); rows[k] = r.lastChild; dl.append(r); } };
    add('type', esc(typeText(it))); if (!(it.f & 1)) add('size', bytes(it.s)); add('date', esc(when(it.m, true)));
    this.clean = show($('.pbox', this.el), path, it, { info: (k, x) => { if (this.key === key) add(k, esc(x)); } });
  }
}

// ---- quick look (space)
export class Look {
  constructor(pane, onOpen) {
    this.pane = pane; this.clean = () => {};
    this.el = el(`<div id="look" role="dialog" aria-modal="true" aria-label="${esc(t('look'))}" tabindex="-1"><div class="lw"><header><span class="lt"></span><span class="li"></span><span class="grow"></span><button class="btn lo">${esc(t('open'))}</button><button class="ib lx" aria-label="${esc(t('close'))}">${ic('x', 18)}</button></header><div class="lb"></div></div></div>`);
    document.body.append(this.el); movable($('.lw', this.el), $('header', this.el));
    $('.lx', this.el).onclick = () => this.close();
    $('.lo', this.el).onclick = () => { const p = this.it; this.close(); onOpen(p); };
    this.el.onpointerdown = e => { if (e.target === this.el) this.close(); };
    this.el.onkeydown = e => {
      if (e.target.closest('video,audio') && e.code === 'Space') { e.stopPropagation(); return; }
      if (e.code === 'Space' || e.key === 'Escape') this.close();
      else if (e.key === 'Enter' && !e.target.closest('button')) $('.lo', this.el).click();
      else if (e.key.startsWith('Arrow') && !e.target.closest('video,audio')) {
        const n = this.pane.focus; this.pane.move(e.key.replace(/Left|Right/, m => (this.pane.per > 1 ? m : (m === 'Left') === (document.documentElement.dir === 'rtl') ? 'Down' : 'Up')), {});
        if (n !== this.pane.focus) this.draw();
      } else if (e.key === 'Tab' || e.key === 'Enter') { e.stopPropagation(); return; }
      e.preventDefault(); e.stopPropagation();
    };
    this.draw(); this.el.focus();
  }
  draw() {
    this.clean();
    const p = this.pane, it = (this.it = p.vis[p.focus]); if (!it) return this.close();
    $('.lt', this.el).innerHTML = nm(base(it.n), '');
    const li = $('.li', this.el); li.innerHTML = it.f & 1 ? esc(t('folder')) : bytes(it.s); const more = {};
    const b = $('.lb', this.el); b.className = 'lb'; b.innerHTML = '';
    this.clean = show(b, p.paths()[0], it, { big: true, info: (k, x) => { if (!more[k]) li.append(' · ', (more[k] = el('<span></span>'))); more[k].textContent = (/^(pages|filesN|dirsN)$/.test(k) ? t(k) + ' ' : '') + x; } });
    if (!this.el.contains(document.activeElement)) this.el.focus();
  }
  close() { this.clean(); this.el.remove(); this.pane.list.focus(); this.onclose?.(); }
}
