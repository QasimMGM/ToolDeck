import { call } from './platform.js';
import { debounce } from './util.js';
export const DEF = {
  lang: 'ar', theme: 'auto', start: 'pc', view: 'details', sort: 'name', desc: false, group: 'none', hidden: false, ext: false, foldersFirst: true, askTrash: true, dirSize: true, index: true, favs: [], colors: {}, colorExp: false, color: 'blue', v: 2,
  preview: true, side: 200, pw: 260, cols: { s: 100, t: 120, d: 170 }, keys: {}, tabs: [], win: null, pack: null, sfx: {},
};
export let S = structuredClone(DEF);
let onFail = () => {};
export async function load(fail) {
  onFail = fail;
  let v = null;
  try { v = await call('settings_load'); } catch { /* first run */ }
  v = v && typeof v === 'object' ? v : {};
  // Settings saved by 0.1.0 get the new starting values once; after that the user's choice stays.
  S = Object.assign(structuredClone(DEF), v, v.v >= 2 ? {} : { ext: DEF.ext, askTrash: DEF.askTrash, v: 2 });
  S.cols = { ...DEF.cols, ...S.cols };
}
let warned = false;
export async function saveNow() {
  try { await call('settings_save', { data: S }); } catch { if (!warned) { warned = true; onFail(); } }
}
export const save = debounce(saveNow, 400);
export function set(o) { Object.assign(S, o); save(); }
