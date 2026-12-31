import { t, lang, rtl } from './i18n.js';
export const $ = (s, r = document) => r.querySelector(s);
export const $$ = (s, r = document) => [...r.querySelectorAll(s)];
export const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
export function el(html) { const d = document.createElement('template'); d.innerHTML = html.trim(); return d.content.firstElementChild; }

// ---- paths
export const sepOf = p => (p.includes('/') && !p.includes('\\') ? '/' : '\\');
export const join = (d, n) => !d ? n : d.replace(/[\\/]$/, '') + sepOf(d) + n;
const rootOf = p => (/^[A-Za-z]:[\\/]?/.exec(p) || /^\\\\[^\\]+\\[^\\]+\\?/.exec(p) || /^\//.exec(p) || [''])[0];
export const dirOf = n => n.slice(0, Math.max(0, n.lastIndexOf('\\'), n.lastIndexOf('/')));
export const isRoot = p => p === rootOf(p) || p + '\\' === rootOf(p);
export function parent(p) {
  if (!p || isRoot(p)) return '';
  const r = rootOf(p), q = p.replace(/[\\/]+$/, ''), i = q.lastIndexOf(sepOf(p));
  return i < r.length ? r : q.slice(0, i);
}
export function base(p) { if (isRoot(p)) return p.replace(/[\\/]$/, '') || p; const q = p.replace(/[\\/]+$/, ''); return q.slice(q.lastIndexOf(sepOf(q)) + 1); }
export function crumbs(p) {
  const v = [];
  for (let q = p; q; q = parent(q)) v.unshift({ path: q, name: base(q) });
  return v;
}
export const samePath = (a, b) => a.replace(/[\\/]+$/, '').toLowerCase() === b.replace(/[\\/]+$/, '').toLowerCase();
export const inside = (c, p) => samePath(c, p) || c.toLowerCase().startsWith(p.replace(/[\\/]+$/, '').toLowerCase() + sepOf(p));
export function cleanPath(s) {
  s = s.trim().replace(/^"|"$/g, '');
  if (/^[A-Za-z]:$/.test(s)) s += '\\';
  if (/^([A-Za-z]:|\\\\)/.test(s)) s = s.replace(/\//g, '\\');
  return isRoot(s) ? s : s.replace(/[\\/]+$/, '');
}

// ---- names
const last = n => n.slice(Math.max(n.lastIndexOf('\\'), n.lastIndexOf('/')) + 1);
export const extOf = n => { n = last(n); const i = n.lastIndexOf('.'); return i > 0 ? n.slice(i + 1).toLowerCase() : ''; };
const AR = /[\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]/;
export const nameDir = n => { const m = /[A-Za-z\u00C0-\u024F\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]/.exec(n); return m && AR.test(m[0]) ? 'rtl' : 'ltr'; };
/** Arabic names that end with a number and an extension: keeps `001.jpg` in one piece. */
export function nameHtml(n) {
  if (nameDir(n) === 'ltr') return esc(n);
  const m = /^(.*[\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF][)\]»\s\-_.]*)([^\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]+)$/s.exec(n);
  return m ? esc(m[1]) + '<bdi dir="ltr">' + esc(m[2]) + '</bdi>' : esc(n);
}
export const nm = (n, cls = 'nm') => `<span class="${cls}" dir="${nameDir(n)}">${nameHtml(n)}</span>`;
export const ltr = s => '\u2066' + s + '\u2069';

const KIND = {};
const add = (k, s) => s.split(' ').forEach(e => (KIND[e] = k));
add('image', 'jpg jpeg jfif png gif webp bmp avif ico svg tif tiff heic heif raw cr2 cr3 nef arw dng psd');
add('video', 'mp4 m4v mov webm mkv avi wmv flv mpg mpeg ts m2ts 3gp ogv');
add('audio', 'mp3 wav ogg opus oga m4a aac flac wma aiff mid');
add('pdf', 'pdf'); add('doc', 'doc docx docm rtf odt epub'); add('sheet', 'xls xlsx xlsm xlsb ods csv'); add('slides', 'ppt pptx pptm pps ppsx odp');
add('zip', 'zip 7z rar tar gz bz2 xz iso cab'); add('text', 'txt md log ini cfg conf srt vtt nfo reg inf');
add('code', 'js mjs ts jsx tsx json html htm css xml yml yaml toml rs py c h cpp hpp cs java kt go php rb sh bat cmd ps1 psm1 sql lua vue svelte vbs');
add('font', 'ttf otf ttc woff woff2'); add('app', 'exe msi msix appx com scr'); add('link', 'lnk url');
export const kindOf = n => KIND[extOf(n)] || '';
export function typeText(it) {
  if (it.f & 1) return t('folder');
  const k = kindOf(it.n), e = extOf(it.n);
  return k ? t('k_' + k) : e ? t('k_other', ltr(e.toUpperCase())) : t('k_none');
}
export const webImage = n => /^(jpe?g|jfif|png|gif|webp|bmp|avif|ico|svg)$/.test(extOf(n));
export const webVideo = n => /^(mp4|m4v|mov|webm|mkv|ogv)$/.test(extOf(n));
export const webAudio = n => /^(mp3|wav|ogg|opus|oga|m4a|aac|flac)$/.test(extOf(n));
export const isOffice = n => /^(docx?|docm|rtf|odt|xlsx?|xlsm|xlsb|ods|pptx?|pptm|ppsx?|odp)$/.test(extOf(n));
export const isText = n => ['text', 'code'].includes(kindOf(n)) || extOf(n) === 'csv';

// ---- numbers
export function bytes(b) {
  const u = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];
  let i = 0;
  while (b >= 1000 && i < 5) { b /= 1024; i++; }
  return ltr((i && b < 10 ? b.toFixed(2) : i && b < 100 ? b.toFixed(1) : Math.round(b)) + ' ' + u[i]);
}
let fmt = {}, fl = '';
export function when(ms, long) {
  if (!ms) return '';
  if (fl !== lang()) {
    fl = lang();
    const loc = fl === 'ar' ? 'ar-IQ-u-nu-latn' : 'en-GB';
    fmt = { d: new Intl.DateTimeFormat(loc, { day: 'numeric', month: 'short', year: 'numeric' }), t: new Intl.DateTimeFormat(loc, { hour: 'numeric', minute: '2-digit', hour12: true }) };
  }
  const d = new Date(ms), now = new Date(), day = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const time = fmt.t.format(d);
  if (!long && ms >= day && ms < day + 864e5) return t('g_today') + ' ' + time;
  if (!long && ms >= day - 864e5 && ms < day) return t('g_yest') + ' ' + time;
  return fmt.d.format(d) + (long ? ' ' + time : '');
}
export function span(s) {
  s = Math.round(s);
  if (s < 60) return t('sec', s);
  if (s < 3600) return t('minU', Math.round(s / 60));
  return t('hourU', Math.floor(s / 3600)) + ' ' + t('minU', Math.round((s % 3600) / 60));
}
export const clock = s => { s = Math.round(s); const p = n => String(n).padStart(2, '0'); return (s >= 3600 ? Math.floor(s / 3600) + ':' + p(Math.floor(s / 60) % 60) : Math.floor(s / 60)) + ':' + p(s % 60); };
export const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
export const debounce = (f, ms) => { let h; return (...a) => { clearTimeout(h); h = setTimeout(() => f(...a), ms); }; };

// ---- icons (one drawing style everywhere)
const I = {
  home: 'M4 11l8-7 8 7v9h-5v-6H9v6H4z', files: 'M3 6h6l2 2h10v11H3z', tools: 'M4 7h9M17 7h3M4 17h3M11 17h9M15 5a2 2 0 1 0 0 4 2 2 0 0 0 0-4M9 15a2 2 0 1 0 0 4 2 2 0 0 0 0-4',
  space: 'M12 3a9 9 0 1 0 9 9h-9zM16 3.5A9 9 0 0 1 20.500 8H16z', system: 'M3 4h18v12H3zM8 20h8M12 16v4', protect: 'M12 3l8 3v6c0 5-3.500 8-8 9-4.500-1-8-4-8-9V6z',
  settings: 'M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6M12 3v3M12 18v3M3 12h3M18 12h3M5.600 5.600l2.100 2.100M16.300 16.300l2.100 2.100M18.400 5.600l-2.100 2.100M7.700 16.300l-2.100 2.100',
  plus: 'M12 5v14M5 12h14', x: 'M6 6l12 12M18 6L6 18', min: 'M6 12h12', max: 'M7 7h10v10H7z', unmax: 'M7 9h8v8H7zM10 9V6h8v8h-3',
  left: 'M19 12H5M11 6l-6 6 6 6', right: 'M5 12h14M13 6l6 6-6 6', up: 'M12 19V5M6 11l6-6 6 6', chevL: 'M14 7l-5 5 5 5', chevR: 'M10 7l5 5-5 5', down: 'M7 10l5 5 5-5',
  search: 'M11 5a6 6 0 1 0 0 12 6 6 0 0 0 0-12M15.500 15.500L20 20', details: 'M4 6h16M4 12h16M4 18h16', icons: 'M5 5h5v5H5zM14 5h5v5h-5zM5 14h5v5H5zM14 14h5v5h-5z', thumbs: 'M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4',
  split: 'M3 5h18v14H3zM12 5v14', pane: 'M3 5h18v14H3zM9 5v14', check: 'M5 12l5 5 9-10', pause: 'M9 6v12M15 6v12', play: 'M8 5l11 7-11 7z', pc: 'M3 5h18v11H3zM9 20h6M12 16v4',
  drive: 'M4 14l2-8h12l2 8v5H4zM4 14h16M16 16.500h.01', usb: 'M8 9h8v11H8zM10 9V4h4v5', net: 'M3 5h18v10H3zM12 15v5M6 20h12', optical: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18M12 10a2 2 0 1 0 0 4 2 2 0 0 0 0-4',
  desktop: 'M3 5h18v11H3zM8 20h8', documents: 'M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h6', downloads: 'M12 4v11M7 11l5 5 5-5M4 20h16', pictures: 'M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4', videos: 'M3 6h13v12H3zM16 10l5-3v10l-5-3', music: 'M9 18V6l10-2v12M9 18a2.500 2.500 0 1 1-5 0 2.500 2.500 0 0 1 5 0M19 16a2.500 2.500 0 1 1-5 0 2.500 2.500 0 0 1 5 0',
  cutI: 'M7 15a3 3 0 1 0 0 6 3 3 0 0 0 0-6M17 15a3 3 0 1 0 0 6 3 3 0 0 0 0-6M8.500 15.500L16 3M15.500 15.500L8 3', copyI: 'M9 8h11v13H9zM5 16H4V3h11v1', pasteI: 'M8 5H5v16h14V5h-3M8 3h8v4H8zM9 12h6M9 16h6', trash: 'M4 7h16M9 7V4h6v3M6 7l1 14h10l1-14M10 11v6M14 11v6', copy: 'M9 8h11v13H9zM5 16H4V3h11v1',
  extractI: 'M12 4v11M7 11l5 5 5-5M4 20h16', extractTo: 'M3 6h6l2 2h10v11H3zM12 10.500v5M9.500 13.500l2.500 2.500 2.500-2.500', packI: 'M4 4h16v5H4zM5 9v11h14V9M10 13h4', lock: 'M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3', eye: 'M2.500 12s3.500-6.500 9.500-6.500 9.500 6.500 9.500 6.500-3.500 6.500-9.500 6.500S2.500 12 2.500 12M12 9.500a2.500 2.500 0 1 0 0 5 2.500 2.500 0 0 0 0-5',
  star: 'M12 4l2.500 5.200 5.500.800-4 3.900 1 5.600-5-2.700-5 2.700 1-5.600-4-3.900 5.500-.800z', send: 'M4 12h15M13 6l6 6-6 6',
  file: 'M6 3h8l4 4v14H6zM14 3v4h4', edit: 'M4 20l1-4L16 5l3 3L8 19zM14 7l3 3', refresh: 'M20 11a8 8 0 1 0-2 6M20 5v6h-6', warn: 'M12 4l9 16H3zM12 10v4M12 17h.01', undo: 'M8 5L4 9l4 4M4 9h10a6 6 0 0 1 0 12h-3', redo: 'M16 5l4 4-4 4M20 9H10a6 6 0 0 0 0 12h3', mkdirI: 'M3 6h6l2 2h10v11H3zM12 11v5M9.500 13.500h5', all: 'M4 4h16v16H4zM8 12l3 3 5-6', noneI: 'M4 4h16v16H4z', inv: 'M4 4h16v16H4zM4 20L20 4', link: 'M10 14L20 4M14 4h6v6M18 14v6H4V6h6',
};
export const ic = (n, s = 20, c = '') => `<svg class="ic ${c}" width="${s}" height="${s}" viewBox="0 0 24 24" aria-hidden="true"><path d="${I[n] || ''}"/></svg>`;
export const logo = s => `<svg class="logo" width="${s}" height="${s}" viewBox="28 24 206 206" aria-hidden="true"><g transform="translate(128 150)"><rect x="-78" y="-104" width="118" height="150" rx="18" fill="var(--l1)" transform="rotate(-16)"/><rect x="-60" y="-112" width="122" height="156" rx="18" fill="var(--l2)" transform="rotate(-3)"/><g transform="rotate(10)"><rect x="-42" y="-116" width="128" height="164" rx="19" fill="#f6f8fb" stroke="var(--l3)" stroke-width="7"/><path d="M-16-76H60M-16-34H60M-16 8H60" stroke="var(--l3)" stroke-width="13" stroke-linecap="round"/><g fill="#f2a33a" stroke="#f6f8fb" stroke-width="5"><circle cx="38" cy="-76" r="14"/><circle cx="4" cy="-34" r="14"/><circle cx="44" cy="8" r="14"/></g></g></g></svg>`;
export const folderSvg = (s, c = '') => `<svg class="fold ${c && 'fc-' + c}" width="${s}" height="${s}" viewBox="0 0 48 48" aria-hidden="true"><path class="f1" d="M5 11.500A2.500 2.500 0 0 1 7.500 9h11l4.500 5h17.500A2.500 2.500 0 0 1 43 16.500V20H5z"/><path class="f2" d="M5 18h38v19.500a2.500 2.500 0 0 1-2.500 2.500h-33A2.500 2.500 0 0 1 5 37.500z"/></svg>`;
export const fileSvg = s => `<svg class="gfile" width="${s}" height="${s}" viewBox="0 0 48 48" aria-hidden="true"><path class="p1" d="M11 5h18l9 9v29H11z"/><path class="p2" d="M29 5v9h9"/></svg>`;
export const backIcon = () => (rtl() ? 'right' : 'left');
export const fwdIcon = () => (rtl() ? 'left' : 'right');
export const chev = () => (rtl() ? 'chevL' : 'chevR');
