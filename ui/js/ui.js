import { t, rtl } from './i18n.js';
import { $, $$, esc, el, ic, chev, clamp } from './util.js';

// ---- menus. An entry: {t, i, k, on, off, sel, sub:[...]} or '-' or null
let stack = [];
export const menuOpen = () => stack.length > 0;
export function closeMenus(from = 0) { stack.splice(from).forEach(m => m.remove()); }
function build(list, depth, done) {
  const m = el('<div class="menu" role="menu"></div>');
  let last = '-';
  for (const e of list.filter(Boolean)) {
    if (e === '-') { if (last !== '-') m.append(el('<hr>')); last = '-'; continue; }
    last = e;
    if (e.note) { m.append(el(`<div class="mnote">${esc(e.note)}</div>`)); continue; }
    if (e.colors) {
      const r = el(`<div class="mcol" role="group" aria-label="${esc(t('folderColor'))}">${e.colors.map(c => `<button data-c="${c}" class="fc-${c}" aria-label="${esc(t(c))}" title="${esc(t(c))}" aria-pressed="${c === e.sel}"></button>`).join('')}</div>`);
      for (const b of $$('button', r)) { b.onpointerenter = () => closeMenus(depth + 1); b.onclick = () => { closeMenus(); e.on(b.dataset.c); }; }
      m.append(r); continue;
    }
    const b = el(`<button role="menuitem${e.sel === undefined ? '' : 'radio'}" ${e.off ? 'disabled' : ''} ${e.sel === undefined ? '' : `aria-checked="${!!e.sel}"`}><span class="mi">${e.sel ? ic('check', 17) : e.svg ? e.svg : e.i ? ic(e.i, 17) : ''}</span><span class="mt">${e.html || esc(e.t)}</span><kbd>${esc(e.k || '')}</kbd>${e.sub ? ic(chev(), 15) : ''}</button>`);
    b.onpointerenter = () => {
      closeMenus(depth + 1);
      if (e.sub && !e.off) { const r = b.getBoundingClientRect(); show(build(e.sub, depth + 1, done), rtl() ? r.left + 3 : r.right - 3, r.top - 6, rtl(), r); }
    };
    if (e.sub) b.onclick = b.onpointerenter;
    else b.onclick = v => { closeMenus(); done?.(); e.on?.(v); };
    m.append(b);
  }
  if (m.lastElementChild?.tagName === 'HR') m.lastElementChild.remove();
  return m;
}
function show(m, x, y, toLeft, anchor) {
  document.body.append(m);
  const w = m.offsetWidth, h = m.offsetHeight;
  let px = toLeft ? x - w : x;
  if (anchor && px < 4) px = anchor.right - 3;
  if (anchor && px + w > innerWidth - 4) px = anchor.left - w + 3;
  m.style.left = clamp(px, 4, Math.max(4, innerWidth - w - 4)) + 'px';
  m.style.top = clamp(y, 4, Math.max(4, innerHeight - h - 4)) + 'px';
  stack.push(m);
}
export function menu(list, x, y) { closeMenus(); show(build(list, 0), x, y, rtl()); }
/** Under a button, lined up with its starting edge. */
export function menuAt(list, b, above) {
  closeMenus();
  const r = b.getBoundingClientRect(), m = build(list, 0);
  show(m, rtl() ? r.right : r.left, r.bottom + 4, rtl());
  if (above) m.style.top = Math.max(4, r.top - m.offsetHeight - 4) + 'px';
}
addEventListener('pointerdown', e => { if (stack.length && !e.target.closest('.menu')) closeMenus(); }, true);
addEventListener('blur', () => closeMenus());
addEventListener('resize', () => closeMenus());
export function menuKey(e) {
  const m = stack.at(-1), v = $$('button:not(:disabled)', m), i = v.indexOf(document.activeElement);
  const inKey = rtl() ? 'ArrowLeft' : 'ArrowRight', outKey = rtl() ? 'ArrowRight' : 'ArrowLeft';
  if (e.key === 'Escape') closeMenus(stack.length - 1);
  else if (e.key === 'ArrowDown') v[(i + 1) % v.length]?.focus();
  else if (e.key === 'ArrowUp') v[(i - 1 + v.length) % v.length]?.focus();
  else if (e.key === 'Enter' || e.key === ' ') v[i]?.click();
  else if (e.key === inKey && i >= 0) { v[i].onpointerenter(); $('button', stack.at(-1))?.focus(); } else if (e.key === outKey && stack.length > 1) closeMenus(stack.length - 1);
  e.preventDefault(); e.stopPropagation();
}

/** Lets `box` be moved by dragging `handle`; its title never leaves the window. */
export function movable(box, handle) {
  let x = 0, y = 0;
  handle.classList.add('mv');
  handle.addEventListener('pointerdown', e => {
    if (e.button || e.target.closest('button')) return;
    const r = box.getBoundingClientRect(), h = handle.offsetHeight, x0 = e.clientX, y0 = e.clientY, sx = x, sy = y;
    handle.setPointerCapture(e.pointerId);
    handle.onpointermove = m => {
      const dx = clamp(m.clientX - x0, 90 - r.right, innerWidth - 90 - r.left), dy = clamp(m.clientY - y0, -r.top, innerHeight - h - r.top);
      x = sx + dx; y = sy + dy; box.style.transform = `translate(${x}px,${y}px)`;
    };
    handle.onpointerup = handle.onpointercancel = () => { handle.onpointermove = null; };
  });
}

// ---- dialogs. No X in the corner: each has its own closing button.
/** buttons: [[value, text, 'main'|'danger'|'start'?]]. Resolves to {v, checked}. Esc gives `esc`; `focus` is the button that Enter presses,
 * or 'input' for the first field. `setup(d)` prepares the fields; `valid(v, d)` may refuse to close. */
export function dialog({ title, body = '', buttons, check, esc: escV = 'cancel', wide, focus, setup, valid }) {
  return new Promise(res => {
    const back = document.activeElement;
    const d = el(`<div class="veil"><div class="dlg ${wide ? 'wide' : ''}" role="dialog" aria-modal="true" aria-label="${esc(title)}"><h2>${esc(title)}</h2><div class="db">${body}</div>
      ${check ? `<label class="chk"><input type="checkbox">${esc(check)}</label>` : ''}<div class="df"></div></div></div>`);
    const f = $('.df', d);
    let busy = false;
    const end = async v => {
      if (busy) return;
      if (valid && v !== escV) { busy = true; const ok = await valid(v, d); busy = false; if (!ok || !d.isConnected) return; }
      const checked = !!$('.chk input', d)?.checked; d.remove(); back?.focus?.(); res({ v, checked });
    };
    for (const [v, text, cls = ''] of buttons) {
      const b = el(`<button class="btn ${cls}">${esc(text)}</button>`);
      b.onclick = () => end(v); b.dataset.v = v;
      f.append(b);
      if (cls === 'start') f.append(el('<span class="grow"></span>'));
    }
    // A press on the title or the text must not take the keyboard away from the buttons.
    d.addEventListener('mousedown', e => { if (!e.target.closest('button,input,textarea,label')) e.preventDefault(); });
    d.addEventListener('keydown', e => {
      if (e.key === 'Escape') { e.preventDefault(); end(escV); }
      if (e.key === 'Enter' && e.target.matches('input:not([type=checkbox])')) { e.preventDefault(); $('.main', f)?.click(); }
      if (e.key === 'Tab') {
        const v = $$('button,input,textarea', d).filter(x => x.offsetParent && !x.disabled), i = v.indexOf(document.activeElement);
        e.preventDefault(); v[(i + (e.shiftKey ? v.length - 1 : 1)) % v.length].focus();
      }
      e.stopPropagation();
    });
    document.body.append(d);
    movable($('.dlg', d), $('h2', d));
    setup?.(d);
    ((focus && (focus === 'input' ? $('.db input', d) : $(`[data-v=${focus}]`, f))) || $('.main', f) || $('.btn', f)).focus();
  });
}
export const modal = () => $('.veil') || $('#look');

/** `last`: an offer to undo or redo, which replaces the offer before it. */
export function toast(text, act, last) {
  const e = el(`<div class="toast"><span>${esc(text)}</span></div>`);
  if (last) { $$('.toast[data-last]').forEach(x => x.remove()); e.dataset.last = 1; }
  if (act) { const b = el(`<button>${esc(act[0])}</button>`); b.onclick = () => { e.remove(); act[1](); }; e.append(b); }
  const box = $('#toasts');
  while (box.children.length > 2) box.firstChild.remove();
  box.append(e);
  setTimeout(() => e.remove(), act ? 7000 : 3500);
}

// ---- quick tips from `data-tip`
let tip, th;
function hide() { clearTimeout(th); tip?.remove(); tip = null; }
addEventListener('pointerover', e => {
  const b = e.target.closest?.('[data-tip]');
  hide();
  if (!b || e.buttons) return;
  th = setTimeout(() => {
    if (!b.isConnected) return;
    tip = el(`<div class="tip">${esc(b.dataset.tip)}</div>`);
    document.body.append(tip);
    const r = b.getBoundingClientRect(), w = tip.offsetWidth, h = tip.offsetHeight;
    tip.style.left = clamp(r.left + r.width / 2 - w / 2, 4, innerWidth - w - 4) + 'px';
    tip.style.top = (r.bottom + h + 10 > innerHeight ? r.top - h - 6 : r.bottom + 6) + 'px';
  }, 350);
});
for (const n of ['pointerdown', 'wheel', 'keydown']) addEventListener(n, hide, true);
export const tipped = (b, text) => { b.dataset.tip = text; b.setAttribute('aria-label', text); return b; };
