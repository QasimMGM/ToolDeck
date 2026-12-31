// Archives: what the preview shows, the dialog for a new one, and the password question.
import { t, errText, countOf, num } from './i18n.js';
import { $, $$, esc, el, ic, bytes, base, nm, ltr, join, chev, folderSvg, fileSvg } from './util.js';
import { call, pickFolder } from './platform.js';
import { S, set } from './store.js';
import { dialog } from './ui.js';
import { sfxOptions } from './sfx.js';

/** What the program can unpack. */
export const isArchive = n => /\.(zip|7z|rar|tar|tgz|tbz2?|txz|tzst|gz|bz2|xz|zst|(7z|zip|tar)\.001)$/i.test(n);

/** The folder that the engine makes for an archive. */
export function stem(n) {
  for (let i = 0; i < 2; i++) { const m = /^(.+)\.(zip|7z|rar|tar|tgz|gz|bz2|tbz2?|xz|txz|zst|tzst|001|part\d+)$/i.exec(n); if (!m) break; n = m[1]; }
  return n;
}

// ---- preview
function tree(l) {
  const top = { dirs: new Map(), files: [], n: 0 };
  l.n.forEach((path, i) => {
    const v = path.split('/').filter(x => x && x !== '.'), dir = l.d[i], name = dir ? null : v.pop();
    let at = top; if (!dir) at.n++;
    for (const x of v) { let k = at.dirs.get(x); if (!k) at.dirs.set(x, (k = { dirs: new Map(), files: [], n: 0 })); at = k; if (!dir) at.n++; }
    if (name) at.files.push([name, l.s[i]]);
  });
  return top;
}
const byName = (a, b) => a.localeCompare(b, undefined, { numeric: true });
function level(box, node, depth, sizes) {
  const pad = `style="padding-inline-start:${10 + depth * 16}px"`;
  for (const [n, k] of [...node.dirs].sort((a, b) => byName(a[0], b[0]))) {
    const r = el(`<button class="zr" aria-expanded="false" ${pad}>${ic(chev(), 13)}${folderSvg(17)}<span class="zn">${nm(n, '')}</span><small>${esc(k.n === 1 ? t('nFile') : t('nFiles', num(k.n)))}</small></button>`), sub = el('<div hidden></div>');
    r.onclick = () => {
      if (!sub.firstChild) level(sub, k, depth + 1, sizes);
      sub.hidden = !sub.hidden; r.setAttribute('aria-expanded', !sub.hidden);
    };
    box.append(r, sub);
    // The only thing on top opens by itself.
    if (!depth && node.dirs.size === 1 && !node.files.length) r.click();
  }
  const files = node.files.sort((a, b) => byName(a[0], b[0])), put = from => {
    for (const [n, s] of files.slice(from, from + 500)) box.append(el(`<div class="zr" ${pad}><i></i>${fileSvg(17)}<span class="zn">${nm(n, '')}</span><small>${sizes ? bytes(s) : ''}</small></div>`));
    if (files.length > from + 500) { const m = el(`<button class="zr" ${pad}><i></i><i></i><span class="zn">…</span></button>`); m.onclick = () => { m.remove(); put(from + 500); }; box.append(m); }
  };
  put(0);
}
/** Shows the content of an archive in `box`. */
export async function contents(box, path, info, isDead, say) {
  let l;
  try { l = await call('archive_list', { path }); } catch (f) { if (!isDead()) say(errText(f), ic(f?.code === 'needpw' ? 'lock' : 'warn', 34)); return; }
  if (isDead()) return;
  const e = el('<div class="zlist" tabindex="0"></div>');
  if (l.n.length) level(e, tree(l), 0, l.size > 0); else e.append(el(`<div class="pno">${esc(t('zipEmpty'))}</div>`));
  if (l.cut) e.append(el(`<div class="zr"><small>${esc(t('firstN', num(l.n.length)))}</small></div>`));
  box.replaceChildren(e);
  info('filesN', ltr(num(l.files))); if (l.size) info('unpacked', bytes(l.size)); if (l.locked) info('protectedK', t('byPw'));
}

// ---- a field that can show what is typed in it
const pwField = (cls, hint = '') => `<span class="fld ${cls}"><input type="password" autocomplete="off" spellcheck="false" dir="auto" placeholder="${esc(hint)}" aria-label="${esc(t('password'))}"><button class="ib" type="button" aria-label="${esc(t('showPw'))}" data-tip="${esc(t('showPw'))}" aria-pressed="false">${ic('eye', 17)}</button></span>`;
function eye(d) {
  const b = $('.fpw button', d), i = $('.fpw input', d);
  b.onclick = () => { const on = i.type === 'password'; i.type = on ? 'text' : 'password'; b.setAttribute('aria-pressed', on); b.classList.toggle('on', on); i.focus(); };
}

/** For a locked archive. */
export async function askPassword(q, many) {
  let text = '';
  const a = await dialog({
    title: t(q.wrong ? 'pwWrong' : 'pwNeed'), body: `<p class="fn">${nm(base(q.path), '')}</p>${pwField('fpw')}`, focus: 'input',
    buttons: [['cancel', t(many ? 'cancelOp' : 'cancel'), many ? 'start' : ''], ...(many ? [['skip', t('skip')]] : []), ['password', t('goOnB'), 'main']],
    setup: eye, valid: (v, d) => { text = $('.fpw input', d).value; if (v === 'password' && !text) { $('.fpw input', d).focus(); return false; } return true; },
  });
  return { v: a.v, text };
}

/** Asks how to compress `src`. Resolves to {dst, opts} or nothing. */
export async function askCompress(src, dir, isDir) {
  const z = { f: 'zip', l: 'normal', ...S.pack }, one = src.length === 1, first = base(src[0]);
  const plain = first.replace(/(.)\.[^.]{1,8}$/, '$1');
  const stem = (one ? (isDir ? first : plain) : base(dir).replace(/[:\\/]/g, '')) || t('archive');
  const free = async n => (await call('free_name', { dir, name: `${n}.${z.f}` }).catch(() => `${n}.${z.f}`)).slice(0, -z.f.length - 1);
  const seg = (k, now, opts) => `<div class="seg" role="radiogroup" data-k="${k}" aria-label="${esc(t(k === 'f' ? 'type' : 'level'))}">${opts.map(([v, x]) => `<button type="button" role="radio" data-v="${v}" aria-checked="${v === now}">${esc(x)}</button>`).join('')}</div>`;
  const row = (k, x) => `<div class="zf"><span>${esc(t(k))}</span>${x}</div>`;
  const name0 = await free(stem);
  let out, x, sfx = false;
  const ext = () => (sfx ? 'exe' : z.f), bare = d => { const n = $('.fnm input', d).value.trim(); return n.toLowerCase().endsWith('.' + ext()) ? n.slice(0, -ext().length - 1) : n; };
  const a = await dialog({
    title: t('packT', one ? '\u2068' + first + '\u2069' : countOf(src.length)), focus: 'input',
    body: row('name', `<span class="fld fnm"><input type="text" spellcheck="false" dir="auto" value="${esc(name0)}" aria-label="${esc(t('name'))}"></span>`)
      + row('saveIn', `<span class="fld fdir"><input type="text" spellcheck="false" dir="ltr" value="${esc(dir)}" aria-label="${esc(t('saveIn'))}"><button class="ib" type="button" aria-label="${esc(t('pick'))}" data-tip="${esc(t('pick'))}">${ic('files', 17)}</button></span>`)
      + row('type', seg('f', z.f, [['zip', 'ZIP'], ['7z', '7z']])) + row('password', pwField('fpw', t('optional')))
      + `<div class="srow"><label class="chk2"><input type="checkbox" class="ssfx">${esc(t('sfx'))}</label><button class="zmore sset" type="button" aria-haspopup="menu" hidden><span>${esc(t('sfxSets'))}</span>${ic('down', 16)}</button></div><div class="zsfx" hidden></div>`
      + `<p class="zmsg" role="alert" hidden></p><button class="zmore" type="button" aria-expanded="false">${ic('down', 16)}<span>${esc(t('moreOpt'))}</span></button><div class="zopt" hidden>${row('level', seg('l', z.l, [['fast', t('lvFast')], ['normal', t('lvNormal')], ['small', t('lvSmall')]]))}<div class="zsfx2" hidden></div></div>`,
    buttons: [['cancel', t('cancel')], ['ok', t('compress'), 'main']],
    setup(d) {
      eye(d);
      const i = $('.fnm input', d); i.select();
      for (const b of $$('.seg button', d)) b.onclick = () => { const s = b.parentNode; z[s.dataset.k] = b.dataset.v; for (const c of s.children) c.setAttribute('aria-checked', c === b); };
      $('.fdir button', d).onclick = async () => { const p = await pickFolder($('.fdir input', d).value).catch(() => null); if (p) $('.fdir input', d).value = p; };
      const m = $('.zmore:not(.sset)', d); m.onclick = () => { const o = $('.zopt', d); o.hidden = !o.hidden; m.setAttribute('aria-expanded', !o.hidden); $('span', m).textContent = t(o.hidden ? 'moreOpt' : 'lessOpt'); };
      $('.ssfx', d).onchange = e => {
        sfx = e.target.checked; x ||= sfxOptions(d, src, () => bare(d), () => { $('.zmsg', d).hidden = true; });
        if (sfx) x.draw();
        for (const c of ['.zsfx', '.zsfx2', '.sset']) $(c, d).hidden = !sfx;
        $('.dlg', d).classList.toggle('wide', sfx);
        // Behind the program there is always a 7z archive.
        for (const b of $$('[data-k=f] button', d)) { b.disabled = sfx && b.dataset.v === 'zip'; b.setAttribute('aria-checked', b.dataset.v === (sfx ? '7z' : z.f)); }
      };
      d.addEventListener('input', () => { $('.zmsg', d).hidden = true; });
    },
    valid(v, d) {
      if (v !== 'ok') return true;
      const no = (k, q) => { const p = $('.zmsg', d); p.textContent = t(k); p.hidden = false; $(q, d).focus(); return false; };
      const n = bare(d), bad = sfx && x.problem(); if (bad) { if (bad[2] && $('.zopt', d).hidden) $('.zmore:not(.sset)', d).click(); return no(bad[0], bad[1]); }
      const to = $('.fdir input', d).value.trim();
      if (!n || /[<>:"/\\|?*\x00-\x1f]/.test(n)) return no('e_badname', '.fnm input');
      if (!/^([a-z]:|\\\\)/i.test(to)) return no('e_notfound', '.fdir input');
      out = { dst: join(to, `${n}.${ext()}`), opts: { format: sfx ? '7z' : z.f, level: z.l, password: $('.fpw input', d).value, sfx: sfx ? x.value() : null } };
      return call('stat', { path: to }).then(s => (s.flags & 1 ? true : no('e_notfound', '.fdir input')), () => no('e_notfound', '.fdir input'));
    },
  });
  if (a.v !== 'ok') return;
  set({ pack: { f: z.f, l: z.l } });
  return out;
}
