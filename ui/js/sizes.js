import { call } from './platform.js';
import { bytes, ltr } from './util.js';

let last = 0;
/** Folder sizes for one part of the screen. `on(sizes, done)` runs as the numbers come in. */
export class Sizes {
  constructor(on) { this.id = ++last; this.on = on; this.gen = 0; }
  /** A new list replaces the old one; an empty list stops the counting. */
  async want(paths, fresh = false) {
    const g = ++this.gen; clearTimeout(this.h);
    if (!paths.length && !this.some) return;
    this.some = paths.length > 0;
    try { await call('sizes_want', { owner: this.id, paths, fresh }); } catch { return; }
    if (this.some) this.ask(g, 40);
  }
  async ask(g, ms) {
    if (g !== this.gen) return;
    let r; try { r = await call('sizes_get', { owner: this.id }); } catch { return; }
    if (g !== this.gen) return;
    this.on(r.sizes, !r.left);
    if (r.left) this.h = setTimeout(() => this.ask(g, Math.min(900, ms * 1.6)), ms);
  }
}
/** [bytes, files, folders, not opened, finished] as text. */
export const sizeText = z => (z ? (z[3] && z[4] ? ltr('≥ ' + bytes(z[0])) : bytes(z[0])) : '');
