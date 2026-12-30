import { t } from './i18n.js';
import { esc, el, extOf } from './util.js';
import { fileUrl } from './platform.js';

let n = 0;
/** Shows a font from its file, without installing it. */
export async function font(box, path, it, big, info, isDead, other) {
  // A collection holds several fonts, which the page can not open: Windows draws its picture.
  if (extOf(it.n) === 'ttc' || it.s > 60e6) return other();
  const fam = 'td-font-' + ++n;
  let face;
  try {
    const r = await fetch(fileUrl(path, it.m)); if (!r.ok) throw r.status;
    const buf = await r.arrayBuffer(), name = await fontName(buf).catch(() => '');
    if (isDead()) return;
    face = await new FontFace(fam, buf).load();
    if (isDead()) return;
    if (name) info('fontName', name);
  } catch (e) { console.info('font', String(e)); if (!isDead()) other(); return; }
  // Kept to this view: the newest preview replaces the font of the one before.
  if (font.last) document.fonts.delete(font.last);
  document.fonts.add((font.last = face));
  await Promise.all(['400 20px Plex', `20px ${fam}`].map(f => document.fonts.load(f, 'ابجAB')));
  if (isDead()) return;
  const ar = covers(fam, 'ابجدهوزحطيكلمنسعفصقرشتثخذضظغ'), en = covers(fam, 'ABCDEFGHIJKLMnopqrstuvwxyz');
  const line = (text, px, dir) => `<div class="fs" dir="${dir}" style="font:${px}px ${fam};text-align:${dir === 'rtl' ? 'right' : 'left'}">${esc(text)}</div>`;
  const sizes = big ? [16, 24, 36, 56, 80] : [14, 20, 28];
  const part = (yes, letters, text, dir, no) => (yes ? line(letters, big ? 30 : 19, dir) + sizes.map(s => (big ? `<div class="fz">${s}</div>` : '') + line(text, s, dir)).join('') : `<div class="fno">${esc(t(no))}</div>`);
  const sym = !ar && !en;
  box.innerHTML = '';
  box.append(el(`<div class="pfont" tabindex="0">${sym ? line(String.fromCodePoint(...glyphs(fam)), big ? 40 : 26, 'ltr') : ''}${part(ar, 'أ ب ت ث ج ح خ د ذ ر ز س ش ص ض ط ظ ع غ ف ق ك ل م ن ه و ي  ٠١٢٣٤٥٦٧٨٩', t('fontAr'), 'rtl', 'noArabic')}<hr>${part(en, 'ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz 0123456789', t('fontEn'), 'ltr', 'noLatin')}</div>`));
}
const cx = document.createElement('canvas').getContext('2d');
/** A letter is in the font when its width does not depend on which font stands behind it. */
function has(fam, ch) {
  return [['Plex', 'monospace'], ['serif', 'monospace'], ['Plex', 'sans-serif']].every(([a, b]) => { const w = f => { cx.font = `100px ${fam},${f}`; return cx.measureText(ch).width; }; return Math.abs(w(a) - w(b)) < 0.01; });
}
const covers = (fam, letters) => [...letters].filter(c => has(fam, c)).length > letters.length * 0.8;
/** Symbol fonts: the first pictures they hold in the usual places. */
function glyphs(fam) {
  const v = [];
  for (const [a, b] of [[0x21, 0x7e], [0xf020, 0xf0ff], [0xe000, 0xe0ff], [0x2600, 0x26ff]]) for (let c = a; c <= b && v.length < 120; c++) if (has(fam, String.fromCodePoint(c))) v.push(c, 32);
  return v.length ? v : [32];
}

/** The full name kept inside the file (table `name`). WOFF2 packs its tables, so those show the file name only. */
async function fontName(buf) {
  const d = new DataView(buf), sig = d.getUint32(0);
  const tag = o => String.fromCharCode(d.getUint8(o), d.getUint8(o + 1), d.getUint8(o + 2), d.getUint8(o + 3));
  let tb;
  if (sig === 0x774f4646) {
    for (let i = 0, o = 44; i < d.getUint16(12); i++, o += 20) if (tag(o) === 'name') {
      const at = d.getUint32(o + 4), len = d.getUint32(o + 8), full = d.getUint32(o + 12), raw = buf.slice(at, at + len);
      tb = len === full ? raw : await new Response(new Blob([raw]).stream().pipeThrough(new DecompressionStream('deflate'))).arrayBuffer();
    }
  } else if (sig === 0x00010000 || sig === 0x4f54544f || sig === 0x74727565) {
    for (let i = 0, o = 12; i < d.getUint16(4); i++, o += 16) if (tag(o) === 'name') tb = buf.slice(d.getUint32(o + 8), d.getUint32(o + 8) + d.getUint32(o + 12));
  }
  if (!tb) return '';
  const v = new DataView(tb), at = v.getUint16(4); let best = '', score = 0;
  for (let i = 0, o = 6; i < v.getUint16(2); i++, o += 12) {
    const plat = v.getUint16(o), lang = v.getUint16(o + 4), id = v.getUint16(o + 6);
    if (id !== 4 && id !== 1) continue;
    const s = (id === 4 ? 4 : 0) + (plat === 3 ? 2 : 1) + (lang === 0x409 || lang === 0 ? 1 : 0); if (s <= score) continue;
    const raw = new Uint8Array(tb, at + v.getUint16(o + 10), v.getUint16(o + 8));
    best = new TextDecoder(plat === 1 ? 'macintosh' : 'utf-16be').decode(raw); score = s;
  }
  return best.trim();
}
