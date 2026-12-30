import { S, save } from './store.js';
// Keys are matched by their place on the keyboard, so they work with the Arabic layout too.
export const DEFAULTS = {
  back: 'Alt+ArrowLeft', forward: 'Alt+ArrowRight', up: 'Backspace', refresh: 'F5', address: 'Ctrl+KeyL', filter: 'Ctrl+KeyF',
  newTab: 'Ctrl+KeyT', closeTab: 'Ctrl+KeyW', nextTab: 'Ctrl+Tab', prevTab: 'Ctrl+Shift+Tab', split: 'F3', switchPane: 'Tab', pane: 'Alt+KeyP',
  look: 'Space', copy: 'Ctrl+KeyC', cut: 'Ctrl+KeyX', paste: 'Ctrl+KeyV', toOther: 'F7', moveOther: 'F8', undo: 'Ctrl+KeyZ', redo: 'Ctrl+KeyY',
  rename: 'F2', mkdir: 'Ctrl+Shift+KeyN', del: 'Delete', delForever: 'Shift+Delete', selectAll: 'Ctrl+KeyA', selectNone: 'Ctrl+Shift+KeyA', invert: 'Ctrl+KeyI', copyPath: 'Ctrl+Shift+KeyC', props: 'Alt+Enter',
  v_details: 'Ctrl+Digit1', v_icons: 'Ctrl+Digit2', v_thumbs: 'Ctrl+Digit3', hidden: 'Ctrl+KeyH', settings: 'Ctrl+Comma',
};
export const keyOf = a => (a in S.keys ? S.keys[a] : DEFAULTS[a]) || '';
export function combo(e) {
  if (/^(Control|Shift|Alt|Meta|OS)/.test(e.code) || !e.code) return '';
  return (e.ctrlKey ? 'Ctrl+' : '') + (e.altKey ? 'Alt+' : '') + (e.shiftKey ? 'Shift+' : '') + e.code.replace('NumpadEnter', 'Enter');
}
const NAMES = { ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓', Comma: ',', Period: '.', Slash: '/', Backslash: '\\', Minus: '-', Equal: '=', Semicolon: ';', Quote: "'", Backquote: '`', BracketLeft: '[', BracketRight: ']', Delete: 'Del', Escape: 'Esc' };
export const pretty = c => c.split('+').map(k => NAMES[k] || k.replace(/^(Key|Digit)/, '')).join('+');
export const shown = a => (keyOf(a) ? pretty(keyOf(a)) : '');
export const actionFor = c => c && Object.keys(DEFAULTS).find(a => keyOf(a) === c);
export function setKey(a, c) { S.keys[a] = c; if (c === DEFAULTS[a]) delete S.keys[a]; save(); }
export function resetKeys() { S.keys = {}; save(); }
