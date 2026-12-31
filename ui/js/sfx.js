// The options of a self-extracting file, inside the compress dialog.
import { t, num } from './i18n.js';
import { $, $$, esc, el, ic, base, ltr, clamp } from './util.js';
import { call, pickFolder } from './platform.js';
import { S, set } from './store.js';
import { dialog, menuAt } from './ui.js';

const EMPTY = { path: '', before: '', with: [], before_go: false, after: '', args: '', title: '', text: '', logo: '', icon: '', mode: 'show', exist: 'ask', temp: false, admin: false, short: false, short_file: '' };
const runs = n => /\.(exe|msi|bat|cmd)$/i.test(n);

/** A list of files to choose from, with a box to find one. `on(value)`; with `many` it stays open and gives the whole list. */
function choose(at, names, now, on, many) {
  document.querySelector('.plst')?.remove();
  const e = el(`<div class="plst" role="listbox"><input type="text" placeholder="${esc(t('findFile'))}" aria-label="${esc(t('findFile'))}" spellcheck="false"><div class="pls"></div></div>`), box = $('.pls', e), q = $('input', e);
  const sel = new Set(many ? now : [now]);
  let i = 0, v = [];
  const close = back => { removeEventListener('pointerdown', out, true); e.remove(); if (back) at.focus(); };
  const out = x => { if (!e.contains(x.target)) close(); };
  const take = n => {
    if (!many) { close(true); on(n); return; }
    if (sel.has(n)) sel.delete(n); else sel.add(n);
    on([...sel]); draw();
  };
  const draw = () => {
    const f = q.value.trim().toLowerCase();
    v = names.filter(n => n.toLowerCase().includes(f)).sort((a, b) => runs(b) - runs(a)).slice(0, 200);
    if (!many && !f) v.unshift('');
    i = clamp(i, 0, Math.max(0, v.length - 1));
    box.innerHTML = v.map((n, k) => `<button tabindex="-1" role="option" aria-selected="${sel.has(n)}" class="${k === i ? 'cur' : ''}">${sel.has(n) ? ic('check', 15) : '<i></i>'}<span>${n ? `<b>${esc(ltr(base(n)))}</b><small dir="ltr">${esc(n)}</small>` : esc(t('nothing'))}</span></button>`).join('') || `<p>${esc(t('noFile'))}</p>`;
    $$('button', box).forEach((b, k) => (b.onclick = () => { i = k; take(v[k]); q.focus(); }));
  };
  q.oninput = () => { i = 0; draw(); };
  e.addEventListener('keydown', k => {
    k.stopPropagation();
    if (k.key === 'Escape' || k.key === 'Tab') { k.preventDefault(); close(true); }
    if (k.key === 'ArrowDown' || k.key === 'ArrowUp') { k.preventDefault(); i += k.key === 'ArrowDown' ? 1 : -1; draw(); $('.cur', box)?.scrollIntoView({ block: 'nearest' }); }
    if (k.key === 'Enter' && v.length) { k.preventDefault(); take(v[i]); }
  });
  document.body.append(e); draw();
  const r = at.getBoundingClientRect(), w = Math.max(r.width, 300), h = Math.min(300, e.offsetHeight);
  e.style.width = w + 'px'; e.style.left = clamp(document.dir === 'rtl' ? r.right - w : r.left, 6, innerWidth - w - 6) + 'px';
  e.style.top = (r.bottom + h + 8 > innerHeight && r.top > h ? r.top - h - 4 : r.bottom + 4) + 'px';
  addEventListener('pointerdown', out, true); q.focus();
}

/** `d`: the dialog, `src`: what is compressed, `name()`: the name of the new file. */
export function sfxOptions(d, src, name, changed) {
  let o = { ...EMPTY }, names = null;
  const main = $('.zsfx', d), more = $('.zsfx2', d);
  const row = (k, x) => `<div class="zf"><span>${esc(t(k))}</span>${x}</div>`;
  const text = (k, hint = '', dir = 'auto') => `<span class="fld"><input type="text" data-o="${k}" spellcheck="false" dir="${dir}" placeholder="${esc(hint)}" value="${esc(o[k])}" aria-label="${esc(hint || t(k))}"></span>`;
  const file = (k, k2) => `<button type="button" class="fld fsel" data-f="${k}" aria-haspopup="listbox" title="${esc(o[k])}"><span class="${o[k] ? '' : 'emp'}">${o[k] ? esc(ltr(base(o[k]))) : esc(t(k2 || 'nothing'))}</span>${ic('down', 16)}</button>`;
  const pic = (k, hint) => `<span class="fld"><input type="text" data-o="${k}" spellcheck="false" dir="ltr" placeholder="${esc(t(hint))}" value="${esc(o[k])}" aria-label="${esc(t(hint))}"><button class="ib" type="button" data-p="${k}" aria-label="${esc(t(hint))}">${ic('files', 17)}</button></span>`;
  const seg = (k, opts) => `<div class="seg" role="radiogroup" data-s="${k}">${opts.map(([v, x]) => `<button type="button" role="radio" data-v="${v}" aria-checked="${String(o[k]) === v}">${esc(t(x))}</button>`).join('')}</div>`;
  const tick = (k, x) => `<label class="chk2"><input type="checkbox" data-c="${k}" ${o[k] ? 'checked' : ''}>${esc(t(x))}</label>`;

  function draw() {
    main.innerHTML = row('sTo', `<span class="fld ${o.temp ? 'dis' : ''}"><input type="text" data-o="path" spellcheck="false" dir="ltr" placeholder="${esc(t('sToHint'))}" value="${esc(o.path)}" aria-label="${esc(t('sTo'))}" ${o.temp ? 'disabled' : ''}><button class="ib spl" type="button" aria-haspopup="menu" aria-label="${esc(t('sPlaces'))}" data-tip="${esc(t('sPlaces'))}" ${o.temp ? 'disabled' : ''}>${ic('down', 16)}</button></span>`)
      + row('sBefore', file('before'))
      + row('sAfter', `<div class="pair">${file('after')}${text('args', t('sArgs'), 'ltr')}</div>`)
      + row('sTitle', text('title', name()));
    more.innerHTML = (o.before ? row('sWith', `<button type="button" class="fld fsel" data-m="with" aria-haspopup="listbox"><span class="${o.with.length ? '' : 'emp'}">${esc(o.with.length ? o.with.length === 1 ? t('nFile') : t('nChosen', num(o.with.length)) : t('nothing'))}</span>${ic('down', 16)}</button>`) + row('sFail', seg('before_go', [['false', 'sStop'], ['true', 'sGo']])) : '')
      + row('sText', `<span class="fld ftx"><textarea data-o="text" rows="2" dir="auto" spellcheck="false" aria-label="${esc(t('sText'))}">${esc(o.text)}</textarea></span>`)
      + row('sPics', `<div class="pair">${pic('logo', 'sLogo')}${pic('icon', 'sIcon')}</div>`)
      + row('sWin', seg('mode', [['show', 'sShow'], ['start', 'sHide1'], ['all', 'sHide2']]))
      + row('sExist', seg('exist', [['ask', 'sAsk'], ['replace', 'replace'], ['skip', 'skip']]))
      + tick('temp', 'sTemp') + tick('admin', 'sAdmin') + (o.temp ? '' : tick('short', 'sShort')) + (o.short && !o.temp ? row('sShortF', file('short_file')) : '');
    for (const e of [main, more]) {
      for (const i of $$('[data-o]', e)) i.oninput = () => { o[i.dataset.o] = i.value; };
      for (const b of $$('[data-s] button', e)) b.onclick = () => { const k = b.parentNode.dataset.s, v = b.dataset.v; o[k] = v === 'true' ? true : v === 'false' ? false : v; for (const c of b.parentNode.children) c.setAttribute('aria-checked', c === b); };
      for (const c of $$('[data-c]', e)) c.onchange = () => { const k = c.dataset.c; o[k] = c.checked; if (k === 'short' && !o.short_file) o.short_file = o.after; if (k !== 'admin') again(`[data-c=${k}]`); changed(); };
      for (const b of $$('[data-f]', e)) b.onclick = async () => { const k = b.dataset.f, v = await list(); choose(b, v, o[k], n => { o[k] = n; again(`[data-f=${k}]`); changed(); }); };
      for (const b of $$('[data-m]', e)) b.onclick = async () => { const v = await list(); choose(b, v.filter(n => n !== o.before), o.with, n => { o.with = n; $('span', b).textContent = n.length ? n.length === 1 ? t('nFile') : t('nChosen', num(n.length)) : t('nothing'); $('span', b).className = n.length ? '' : 'emp'; }, true); };
      for (const b of $$('[data-p]', e)) b.onclick = async () => { const k = b.dataset.p, p = await pickFolder(o[k] || src[0], k === 'logo' ? 'image' : 'icon').catch(() => null); if (p) { o[k] = p; $(`[data-o=${k}]`, e).value = p; } };
    }
    $('.spl', main).onclick = e => {
      const to = p => () => { o.path = p && `${p}\\${name()}`; if (p === '%ProgramFiles%') o.admin = true; again('[data-o=path]'); };
      menuAt([['pNext', ''], ['pDesk', '%Desktop%'], ['pDocs', '%Documents%'], ['pUser', '%LocalAppData%\\Programs'], ['pProg', '%ProgramFiles%']].map(([k, p]) => ({ t: t(k), on: to(p) })), e.currentTarget);
    };
  }
  const again = focus => { draw(); $(focus, d)?.focus(); };
  const list = async () => (names ||= await call('pack_names', { src }).catch(() => []));

  // ---- options saved under a name
  const sets = $('.sset', d);
  sets.onclick = () => {
    const all = S.sfx || {};
    menuAt([...Object.keys(all).sort().map(n => ({ t: n, sub: [{ t: t('sfxUse'), i: 'check', on: () => { o = { ...EMPTY, ...all[n] }; draw(); changed(); } }, { t: t('del'), i: 'trash', on: () => { const v = { ...S.sfx }; delete v[n]; set({ sfx: v }); } }] })), '-', { t: t('sfxSave'), i: 'plus', on: save }], sets);
  };
  async function save() {
    let n = '';
    const a = await dialog({ title: t('sfxName'), focus: 'input', body: `<span class="fld"><input type="text" dir="auto" maxlength="60" spellcheck="false" value="${esc(o.title || name())}" aria-label="${esc(t('sfxName'))}"></span>`, buttons: [['cancel', t('cancel')], ['ok', t('save'), 'main']], setup: e => $('.db input', e).select(), valid: (v, e) => { n = $('.db input', e).value.trim(); return !!n; } });
    if (a.v === 'ok') set({ sfx: { ...S.sfx, [n]: { ...o, with: [...o.with] } } });
  }
  draw();
  return {
    draw,
    /** What is wrong: [text, where, in the hidden part], or nothing. */
    problem: () => (o.temp && !o.after ? ['needAfter', '[data-f=after]'] : o.short && !o.temp && !o.short_file ? ['needShort', '[data-f=short_file]', true] : null),
    value: () => ({ ...o, title: o.title.trim() || name(), short_file: o.short && !o.temp ? o.short_file : '', short_name: o.title.trim() || name() }),
  };
}
