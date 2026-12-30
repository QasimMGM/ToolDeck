import { call } from './platform.js';
import { debounce } from './util.js';
export const DEF = {
  lang: 'ar', theme: 'auto', start: 'pc', view: 'details', sort: 'name', desc: false, group: 'none', hidden: false, ext: true, foldersFirst: true, askTrash: false,
  preview: true, side: 200, pw: 260, cols: { s: 100, t: 120, d: 170 }, keys: {}, tabs: [], win: null,
};
export let S = structuredClone(DEF);
let onFail = () => {};
export async function load(fail) {
  onFail = fail;
  let v = null;
  try { v = await call('settings_load'); } catch { /* first run */ }
  S = Object.assign(structuredClone(DEF), v && typeof v === 'object' ? v : {});
  S.cols = { ...DEF.cols, ...S.cols };
}
let warned = false;
export async function saveNow() {
  try { await call('settings_save', { data: S }); } catch { if (!warned) { warned = true; onFail(); } }
}
export const save = debounce(saveNow, 400);
export function set(o) { Object.assign(S, o); save(); }
