// The same comparing as in the engine (core/src/query.rs), for the open folder and for PDF text.
export function fold(s) {
  if (/^[\x00-\x7f]*$/.test(s)) return s.toLowerCase();
  return s.replace(/[\u0640\u064B-\u0652\u0670\u200E\u200F]/g, '').replace(/[أإآٱ]/g, 'ا').replace(/[ىی]/g, 'ي').replace(/ة/g, 'ه').replace(/ک/g, 'ك')
    .replace(/[٠-٩]/g, c => c.charCodeAt(0) - 0x660).replace(/[۰-۹]/g, c => c.charCodeAt(0) - 0x6f0).toLowerCase();
}
export class Match {
  constructor(q) {
    const v = [];
    fold(q).split('"').forEach((p, i) => (i % 2 ? v.push(p.trim()) : v.push(...p.split(/\s+/))));
    this.words = v.filter(Boolean);
    this.terms = this.words.map(w => (/[*?]/.test(w) ? new RegExp('^' + w.replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\?/g, '.') + '$', 'su') : w));
  }
  name(n) { n = fold(n); return this.terms.every(x => (typeof x === 'string' ? n.includes(x) : x.test(n))); }
}
