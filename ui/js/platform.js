// The only file that knows whether we run inside the program or in the test browser.
const T = window.__TAURI__;
export const desktop = !!T;
const ROOT = desktop ? 'http://td.localhost' : '/td';

export async function call(cmd, args = {}) {
  if (desktop) return T.core.invoke('call', { cmd, args });
  const r = await fetch('/api/' + cmd, { method: 'POST', body: JSON.stringify(args) });
  const j = JSON.parse(await r.text());
  if (!r.ok) throw j;
  return j;
}
export async function shell(what, paths, extended = false) {
  if (desktop) return T.core.invoke('shell', { what, paths, extended });
  (window.__shell ||= []).push({ what, paths });
  return false;
}
/** The Windows dialog that chooses a folder, or a file ('image', 'icon'); nothing when it is closed. */
export const pickFolder = async (start, kind = 'folder') => (desktop ? T.core.invoke('pick', { start, kind }) : window.__pick || null);
const enc = encodeURIComponent;
export const fileUrl = (p, v = '') => `${ROOT}/file?p=${enc(p)}&v=${v}`;
export const thumbUrl = (p, s, v = '') => `${ROOT}/thumb?p=${enc(p)}&s=${s}&v=${v}`;
export const iconUrl = (n, real, v = '') => `${ROOT}/icon?n=${enc(n)}${real ? '&r=1' : ''}&v=${v}`;
export const startPath = () => (desktop ? T.core.invoke('start_path') : null);

const w = desktop ? T.window.getCurrentWindow() : null;
export const win = {
  min: () => w?.minimize(),
  max: () => w?.toggleMaximize(),
  close: () => w?.close(),
  destroy: () => w?.destroy(),
  drag: () => w?.startDragging(),
  show: async () => { await w?.show(); await w?.setFocus(); },
  isMax: async () => (w ? w.isMaximized() : false),
  title: t => { document.title = t; w?.setTitle(t); },
  async restore(s) {
    if (!w || !s?.w) return;
    const sw = screen.availWidth, sh = screen.availHeight;
    await w.setSize(new T.window.LogicalSize(Math.min(s.w, sw), Math.min(s.h, sh)));
    await w.center();
    if (s.max) await w.toggleMaximize();
  },
  onResize: f => (w ? w.onResized(f) : addEventListener('resize', f)),
  onClose: f => w?.onCloseRequested(f),
  /** Files dragged from other programs. Positions arrive in screen dots. */
  onDrop: f => T?.webview.getCurrentWebview().onDragDropEvent(e => {
    const p = e.payload, k = devicePixelRatio || 1;
    f(p.type, p.position ? { x: p.position.x / k, y: p.position.y / k } : null, p.paths);
  }),
};
