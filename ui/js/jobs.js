import { t, count, countOf, num, errText } from './i18n.js';
import { $, esc, el, ic, bytes, span, base, nm, when, ltr, webImage, fileSvg } from './util.js';
import { call, fileUrl, thumbUrl } from './platform.js';
import { dialog, toast } from './ui.js';
import { askPassword } from './archive.js';

const cards = new Map(), asked = new Set(), closed = new Set();
let host, going = false, active = 0;
export const running = () => active;
export function init(h) { host = h; }

export async function start(op, src, dst, opts) {
  if (!src.length) return;
  try { const id = await call('start', { op, src, dst, opts }); kick(); return id; } catch (f) { toast(errText(f)); }
}
async function back(cmd) { try { await call(cmd); kick(); } catch (f) { toast(errText(f)); } }
export const undo = () => back('undo');
export const redo = () => back('redo');
const ctl = (id, action, more = {}) => call('job_ctl', { id, action, ...more }).catch(() => {});

function kick() { active = Math.max(active, 1); if (!going) { going = true; tick(); } }
async function tick() {
  let v = [];
  try { v = await call('jobs'); } catch { /* try again */ }
  let live = 0;
  for (const j of v) {
    if (closed.has(j.id)) continue;
    const over = j.status === 'done' || j.status === 'cancelled';
    if (!over) { live++; card(j); if (j.status === 'ask' && !asked.has(j.id)) question(j); } else { closed.add(j.id); finish(j); }
  }
  active = live;
  if (live) setTimeout(tick, 130); else going = false;
}

function title(j) {
  const n = j.count === 1 ? '\u2068' + base(j.first || '') + '\u2069' : countOf(j.count);
  return j.op === 'undo' || j.op === 'redo' ? t('j_' + j.op) : t('j_' + j.op, n, '\u2068' + base(j.dst || '') + '\u2069');
}
function card(j) {
  let c = cards.get(j.id);
  if (!c) { c = { t0: performance.now(), sp: 0, lb: 0, lt: performance.now() }; cards.set(j.id, c); }
  // Small operations finish before anything needs to appear.
  if (!c.el && performance.now() - c.t0 < 450 && j.status !== 'paused') return;
  if (!c.el) {
    c.el = el(`<div class="job"><div class="jt"></div><div class="jb"><i></i></div><div class="js"></div><div class="ja"><button class="btn sm jp"></button><button class="btn sm jc">${esc(t('cancel'))}</button></div></div>`);
    $('#jobs').append(c.el);
    $('.jp', c.el).onclick = () => ctl(j.id, c.paused ? 'resume' : 'pause');
    $('.jc', c.el).onclick = () => ctl(j.id, 'cancel');
  }
  const now = performance.now(), b = j.total_b > 0;
  if (now - c.lt > 400) { const s = Math.max(0, (j.done_b - c.lb) / ((now - c.lt) / 1000)); c.sp = c.sp ? c.sp * 0.7 + s * 0.3 : s; c.lb = j.done_b; c.lt = now; }
  c.paused = j.status === 'paused';
  $('.jt', c.el).textContent = title(j);
  const p = b ? j.done_b / j.total_b : j.total_n ? j.done_n / j.total_n : 0;
  $('.jb i', c.el).style.width = Math.min(100, p * 100) + '%';
  $('.jb', c.el).classList.toggle('st', c.paused);
  // Some archives do not tell how much is in them.
  const blind = j.op === 'extract' && !b && j.done_b > 0; $('.jb', c.el).classList.toggle('blind', blind);
  $('.jp', c.el).textContent = t(c.paused ? 'resume' : 'pause');
  $('.jp', c.el).hidden = j.status === 'queued';
  $('.js', c.el).innerHTML = j.status === 'queued' ? esc(t('queued')) : c.paused ? esc(t('paused')) : j.status === 'ask' ? esc(t('waiting')) : !j.done_n && !j.done_b && !j.cur ? esc(t('counting'))
    : blind ? bytes(j.done_b) : [b ? ltr(`${bytes(j.done_b)} / ${bytes(j.total_b)}`) : ltr(`${num(j.done_n)} / ${num(j.total_n)}`), b && c.sp > 1000 ? ltr(bytes(c.sp) + '/s') : '', b && c.sp > 1000 ? esc(t('left', span((j.total_b - j.done_b) / c.sp))) : ''].filter(Boolean).join(' · ');
}

async function finish(j) {
  const c = cards.get(j.id); cards.delete(j.id);
  c?.el?.remove();
  ctl(j.id, 'dismiss');
  await host.finished(j);
  if (j.fail_n) {
    const list = () => dialog({ title: t('doneFail', count(j.fail_n)), wide: true, body: `<ul class="fails">${j.fails.map(f => `<li><b>${nm(base(f.path || ''), '')}</b><span>${esc(errText(f))}</span><small dir="ltr">${esc(f.path || '')}</small></li>`).join('')}</ul>`, buttons: [['ok', t('close'), 'main']] });
    if (j.fail_n === 1) toast(`${base(j.fails[0].path || '')}: ${errText(j.fails[0])}`); else toast(t('doneFail', count(j.fail_n)), [t('showList'), list]);
  } else if (j.status === 'cancelled') toast(t('cancelled'));
  else if (j.op === 'extract' || j.op === 'compress') host.packed(j);
  else if (j.op === 'trash') {
    const n = j.count - j.gone - j.skipped, name = k => (j.count === 1 ? '\u2068' + base(j.first) + '\u2069' : count(k));
    if (j.gone) toast(t('goneT', name(j.gone)));
    if (n > 0) toast(t('trashed', name(n)), [t('undo'), undo], true);
  } else if (j.op === 'undo') toast(t('undone'), [t('redo'), redo], true);
  else if (j.op === 'redo') toast(t('redone'), [t('undo'), undo], true);
}

let line = Promise.resolve();
function question(j) {
  asked.add(j.id);
  line = line.then(async () => {
    const q = j.ask, a = await (q.kind === 'conflict' ? conflict(q) : q.kind === 'space' ? space(q) : q.kind === 'nobin' ? noBin(q) : q.kind === 'password' ? askPassword(q, j.count > 1) : problem(q));
    await ctl(j.id, a.v === 'cancel' ? 'cancel' : 'answer', { choice: a.v, all: a.checked, text: a.text });
    asked.delete(j.id);
  });
}
function conflict(q) {
  const a = q.src, b = q.dst;
  const side = (x, o, k) => {
    const n = base(x.path), pic = x.dir ? '' : `<img alt="" src="${esc(thumbUrl(x.path, 128, x.mtime))}" data-alt="${webImage(n) ? esc(fileUrl(x.path, x.mtime)) : ''}">`;
    return `<div class="side"><h3>${esc(t(k))}</h3><div class="sp">${pic}</div><div>${x.dir ? esc(t('folder')) : bytes(x.size)}${!x.dir && x.size > o.size ? ` <em>${esc(t('larger'))}</em>` : ''}</div><div>${esc(when(x.mtime, true))}${x.mtime > o.mtime + 1999 ? ` <em>${esc(t('newer'))}</em>` : ''}</div></div>`;
  };
  const p = dialog({ title: t(q.can_replace ? 'q_conf' : 'q_confD'), wide: true, body: `<p class="fn">${nm(base(b.path), '')}</p><div class="sides">${side(a, b, 'incoming')}${side(b, a, 'existing')}</div>`, check: t('applyAll'),
    buttons: [['cancel', t('cancelOp'), 'start'], ['skip', t('skip')], ['both', t('both'), q.can_replace ? '' : 'main'], ...(q.can_replace ? [['replace', t('replace'), 'main']] : [])] });
  for (const i of document.querySelectorAll('.dlg .sp img')) i.onerror = () => { if (i.dataset.alt) { i.src = i.dataset.alt; i.dataset.alt = ''; } else i.parentNode.innerHTML = fileSvg(48); };
  return p;
}
const problem = q => dialog({ title: t('q_err'), body: `<p class="fn">${nm(base(q.fail.path || ''), '')}</p><p>${esc(errText(q.fail))}</p><p class="pth2" dir="ltr">${esc(q.fail.path)}</p>`, check: t('skipAll'), buttons: [['cancel', t('cancelOp'), 'start'], ['skip', t('skip')], ['retry', t('retry'), 'main']] })
  .then(a => ({ v: a.v, checked: a.v === 'skip' && a.checked }));
const noBin = q => dialog({ title: t('q_nobin'), body: `<p class="fn">${nm(base(q.path), '')}</p><p>${esc(t('q_nobinT'))}</p><p class="pth2" dir="ltr">${esc(q.path)}</p>`, check: t('doRest'), focus: 'skip', buttons: [['cancel', t('cancelOp'), 'start'], ['skip', t('keepIt')], ['delete', t('delForever'), 'main danger']] });
const space = q => dialog({ title: t('q_space'), body: `<p>${t('q_spaceT', bytes(q.need), bytes(q.free))}</p>`, buttons: [['go', t('goOn'), 'start'], ['cancel', t('cancelOp')], ['retry', t('retry'), 'main']] });
