// Favourite folders and folder colours. Both are kept by path and follow a folder that moves.
import { S, save } from './store.js';
import { samePath, inside } from './util.js';
import { call } from './platform.js';

export const COLORS = ['yellow', 'red', 'orange', 'green', 'blue', 'violet', 'pink', 'grey'];
const key = p => p.replace(/[\\/]+$/, '').toLowerCase();
let map, from;
/** '' for the usual yellow. */
export function colorOf(p) {
  if (from !== S.colors) { from = S.colors; map = new Map(Object.entries(S.colors).map(([k, c]) => [key(k), c])); }
  return map.size ? map.get(key(p)) || '' : '';
}
const put = o => { S.colors = o; save(); };
export function setColor(paths, c, error) {
  const o = Object.fromEntries(Object.entries(S.colors).filter(([k]) => !paths.some(p => samePath(p, k))));
  if (c !== 'yellow') for (const p of paths) o[p] = c;
  put(o);
  if (S.colorExp) icons(paths, error);
}
/** File Explorer shows a colour through a small hidden file in the folder; without the option it is taken away. */
export async function icons(paths, error) {
  try { const bad = await call('folder_icons', { list: paths.map(path => ({ path, color: (S.colorExp && colorOf(path)) || null })) }); if (bad.length) error?.(bad[0], bad[0].path); } catch (f) { error?.(f); }
}

export const isFav = p => S.favs.some(f => samePath(f, p));
export function addFavs(v) { S.favs = [...S.favs, ...v.filter(p => !isFav(p))]; save(); }
export function dropFav(p) { S.favs = S.favs.filter(f => !samePath(f, p)); save(); }
export function upFav(p) { const v = [...S.favs], i = v.indexOf(p); if (i > 0) { [v[i - 1], v[i]] = [v[i], v[i - 1]]; S.favs = v; save(); } }

/** pairs: [from, to] of folders that were renamed or moved. */
export function follow(pairs) {
  const now = p => { for (const [a, b] of pairs) if (inside(p, a)) return b + p.slice(a.length); return p; };
  if (S.favs.some(p => now(p) !== p)) { S.favs = S.favs.map(now); save(); }
  if (Object.keys(S.colors).some(p => now(p) !== p)) put(Object.fromEntries(Object.entries(S.colors).map(([p, c]) => [now(p), c])));
}
