import { pdfLib } from './preview.js';
import { fold } from './match.js';

// PDF files often cut words into pieces, so spaces are left out on both sides.
const plain = s => fold(s.normalize('NFKC')).replace(/\s+/g, '');
const RTL = /[\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]/;
/** Many PDF files store Arabic letter by letter, from left to right as on the paper. So the text is
    taken twice: as it is stored, and put together again from the places of the pieces. */
function texts(items) {
  const v = items.filter(x => x.str), lines = [];
  for (const x of v) {
    const X = x.transform[4], y = x.transform[5], h = Math.abs(x.transform[3]) || 8;
    let l = lines.at(-1);
    if (!l || Math.abs(l.y - y) > h * 0.4) lines.push((l = { y, v: [] }));
    l.v.push({ s: x.str, x: X });
  }
  const back = lines.map(({ v }) => {
    if (!v.some(p => RTL.test(p.s))) return '';
    v.sort((a, b) => b.x - a.x);
    const out = []; let run = [];
    for (const p of v) { if (RTL.test(p.s) || !p.s.trim()) { out.push(...run.reverse(), p.s); run = []; } else run.push(p.s); }
    return [...out, ...run.reverse()].join('');
  });
  return plain(v.map(x => x.str).join('')) + '\n' + plain(back.join(''));
}
/** Are all the words somewhere in the text of this PDF? */
export async function pdfHas(url, match, live) {
  const left = new Set(match.words.filter(w => !/[*?]/.test(w)).map(plain));
  if (!left.size) return false;
  const lib = await pdfLib(), V = new URL('../vendor/pdfjs/', import.meta.url).href;
  const task = lib.getDocument({ url, standardFontDataUrl: V + 'standard_fonts/', wasmUrl: V + 'wasm/', isEvalSupported: false, disableFontFace: true, verbosity: 0 });
  try {
    const doc = await task.promise;
    for (let i = 1; i <= doc.numPages && left.size && live(); i++) {
      const pg = await doc.getPage(i), c = await pg.getTextContent();
      const text = texts(c.items);
      for (const w of left) if (text.includes(w)) left.delete(w);
      pg.cleanup();
    }
    return !left.size;
  } finally { task.destroy(); }
}
