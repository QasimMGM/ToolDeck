//! Windows shell parts: icons, thumbnails, clipboard, opening files, the system context menu.

use crate::err::{Fail, Res};
use crate::fsutil::win_io;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use windows::core::{Interface, PCSTR, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LBUTTON, VK_SHIFT};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn bad(p: &Path) -> impl Fn(windows::core::Error) -> Fail + '_ {
    move |e| Fail::io(&win_io(e), p)
}
fn z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
/// The shell does not accept the long-path form.
fn shell_path(p: &Path) -> Vec<u16> {
    z(&p.to_string_lossy().replace('/', "\\"))
}

/// An empty card reader is not worth a "There is no disk in the drive" message.
pub fn quiet_drives() {
    use windows::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX};
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    }
}

static OWNER: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// The program's window. Windows wants one as the owner of what is put on the clipboard.
pub fn set_owner(hwnd: isize) {
    OWNER.store(hwnd, std::sync::atomic::Ordering::SeqCst);
}

pub fn com_init() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
}

// --- Pictures --------------------------------------------------------------------------------

fn to_png(w: u32, h: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::Fast);
    e.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(out)
}

unsafe fn pixels(bmp: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    let mut b = BITMAP::default();
    if GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as *mut _)) == 0 {
        return None;
    }
    let (w, h) = (b.bmWidth, b.bmHeight.abs());
    if w <= 0 || h <= 0 || w > 4096 || h > 4096 {
        return None;
    }
    let mut bi = BITMAPINFO::default();
    bi.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        ..Default::default()
    };
    let mut v = vec![0u8; (w * h * 4) as usize];
    let dc = GetDC(None);
    let n = GetDIBits(dc, bmp, 0, h as u32, Some(v.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
    ReleaseDC(None, dc);
    if n == 0 {
        return None;
    }
    Some((w as u32, h as u32, v))
}

/// The picture Windows shows for this file: a thumbnail when there is one, else its icon.
pub fn thumb(p: &Path, size: i32) -> Option<Vec<u8>> {
    com_init();
    unsafe {
        let w = shell_path(p);
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).ok()?;
        let mut tries = 0;
        let bmp = loop {
            match f.GetImage(SIZE { cx: size, cy: size }, SIIGBF_RESIZETOFIT) {
                Ok(b) => break b,
                // "Not ready yet": Windows is still making it.
                Err(e) if e.code().0 as u32 == 0x8000_000A && tries < 4 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(40 * tries));
                }
                Err(_) => return None,
            }
        };
        let r = pixels(bmp);
        let _ = DeleteObject(bmp.into());
        let (w, h, mut v) = r?;
        if w < 8 && h < 8 {
            return None; // An empty answer instead of a picture.
        }
        let opaque = v.chunks_exact(4).all(|c| c[3] == 0);
        for c in v.chunks_exact_mut(4) {
            c.swap(0, 2);
            if opaque {
                c[3] = 255;
            } else if c[3] != 0 && c[3] != 255 {
                // Shell pictures come multiplied by their transparency; PNG wants plain colours.
                let a = c[3] as u32;
                for i in 0..3 {
                    c[i] = ((c[i] as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        to_png(w, h, &v)
    }
}

/// Icon of a file type (`.pdf`), or of one file when `real` (programs and shortcuts have their own).
pub fn icon(name: &str, real: bool) -> Option<Vec<u8>> {
    com_init();
    unsafe {
        let w = z(&name.replace('/', "\\"));
        let mut i = SHFILEINFOW::default();
        let mut fl = SHGFI_ICON | SHGFI_LARGEICON;
        if !real {
            fl |= SHGFI_USEFILEATTRIBUTES;
        }
        let r = SHGetFileInfoW(PCWSTR(w.as_ptr()), FILE_ATTRIBUTE_NORMAL, Some(&mut i), size_of::<SHFILEINFOW>() as u32, fl);
        if r == 0 || i.hIcon.is_invalid() {
            return None;
        }
        let mut info = ICONINFO::default();
        let ok = GetIconInfo(i.hIcon, &mut info).is_ok();
        let _ = DestroyIcon(i.hIcon);
        if !ok {
            return None;
        }
        let col = pixels(info.hbmColor);
        let mask = pixels(info.hbmMask);
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        let (w, h, mut v) = col?;
        let no_alpha = v.chunks_exact(4).all(|c| c[3] == 0);
        for (k, c) in v.chunks_exact_mut(4).enumerate() {
            c.swap(0, 2);
            if no_alpha {
                let hidden = mask.as_ref().and_then(|m| m.2.get(k * 4)).map(|x| *x != 0).unwrap_or(false);
                c[3] = if hidden { 0 } else { 255 };
            }
        }
        to_png(w, h, &v)
    }
}

// --- Clipboard -------------------------------------------------------------------------------

struct Clip;
impl Clip {
    fn open() -> Res<Clip> {
        let own = OWNER.load(std::sync::atomic::Ordering::SeqCst);
        let own = (own != 0).then_some(HWND(own as *mut _));
        // Another program may be holding it for a moment.
        for _ in 0..20 {
            if unsafe { OpenClipboard(own) }.is_ok() {
                return Ok(Clip);
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        Err(Fail::new("clipboard", ""))
    }
}
impl Drop for Clip {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}
unsafe fn put(format: u32, data: &[u8]) -> Res<()> {
    let e = |_| Fail::new("clipboard", "");
    let g = GlobalAlloc(GMEM_MOVEABLE, data.len()).map_err(e)?;
    let p = GlobalLock(g) as *mut u8;
    std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
    let _ = GlobalUnlock(g);
    SetClipboardData(format, Some(HANDLE(g.0))).map_err(e)?;
    Ok(())
}
fn effect_format() -> u32 {
    let n = z("Preferred DropEffect");
    unsafe { RegisterClipboardFormatW(PCWSTR(n.as_ptr())) }
}

/// The same data File Explorer writes, so paste works there too.
pub fn clip_set(paths: &[PathBuf], cut: bool) -> Res<()> {
    let mut d: Vec<u8> = Vec::new();
    d.extend(20u32.to_le_bytes()); // where the names start
    d.extend([0u8; 12]);
    d.extend(1u32.to_le_bytes()); // wide letters
    for p in paths {
        d.extend(shell_path(p).iter().flat_map(|c| c.to_le_bytes()));
    }
    d.extend([0, 0]);
    let _c = Clip::open()?;
    unsafe {
        EmptyClipboard().map_err(|_| Fail::new("clipboard", ""))?;
        put(CF_HDROP.0 as u32, &d)?;
        put(effect_format(), &(if cut { 2u32 } else { 5u32 }).to_le_bytes())
    }
}

pub fn clip_text(t: &str) -> Res<()> {
    let d: Vec<u8> = z(t).iter().flat_map(|c| c.to_le_bytes()).collect();
    let _c = Clip::open()?;
    unsafe {
        EmptyClipboard().map_err(|_| Fail::new("clipboard", ""))?;
        put(CF_UNICODETEXT.0 as u32, &d)
    }
}

pub fn clip_get() -> Res<Value> {
    let _c = Clip::open()?;
    unsafe {
        let Ok(h) = GetClipboardData(CF_HDROP.0 as u32) else { return Ok(json!({ "paths": [], "cut": false })) };
        let drop = HDROP(h.0);
        let n = DragQueryFileW(drop, u32::MAX, None);
        let mut v = vec![];
        for i in 0..n {
            let len = DragQueryFileW(drop, i, None) as usize;
            let mut b = vec![0u16; len + 1];
            DragQueryFileW(drop, i, Some(&mut b));
            v.push(String::from_utf16_lossy(&b[..len]));
        }
        let mut cut = false;
        if let Ok(h) = GetClipboardData(effect_format()) {
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u32;
            if !p.is_null() {
                cut = *p & 2 != 0;
                let _ = GlobalUnlock(g);
            }
        }
        Ok(json!({ "paths": v, "cut": cut }))
    }
}

/// After a cut was pasted, nothing should stay to paste again.
pub fn clip_clear() {
    if let Ok(_c) = Clip::open() {
        let _ = unsafe { EmptyClipboard() };
    }
}

// --- Opening ---------------------------------------------------------------------------------

pub fn mods() -> Value {
    let d = |k: i32| unsafe { GetAsyncKeyState(k) } < 0;
    json!({ "ctrl": d(VK_CONTROL.0 as i32), "shift": d(VK_SHIFT.0 as i32), "button": d(VK_LBUTTON.0 as i32) })
}

pub fn open(p: &Path) -> Res<()> {
    com_init();
    let f = shell_path(p);
    let d = shell_path(p.parent().unwrap_or(p));
    let r = unsafe { ShellExecuteW(None, PCWSTR::null(), PCWSTR(f.as_ptr()), PCWSTR::null(), PCWSTR(d.as_ptr()), SW_SHOWNORMAL) };
    match r.0 as usize {
        n if n > 32 => Ok(()),
        // No program for this type: Windows asks which one to use.
        31 => open_with(p, 0),
        n => Err(Fail::io(&std::io::Error::from_raw_os_error(n as i32), p)),
    }
}

pub fn open_with(p: &Path, hwnd: isize) -> Res<()> {
    com_init();
    let f = shell_path(p);
    let i = OPENASINFO { pcszFile: PCWSTR(f.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_EXEC | OAIF_ALLOW_REGISTRATION };
    match unsafe { SHOpenWithDialog(Some(HWND(hwnd as *mut _)), &i) } {
        Err(e) if e.code().0 as u32 == 0x8007_04C7 => Ok(()), // closed by the user
        r => r.map_err(bad(p)),
    }
}

/// Shows the item selected in File Explorer.
pub fn reveal(p: &Path) -> Res<()> {
    com_init();
    unsafe {
        let w = shell_path(p);
        let mut id: *mut ITEMIDLIST = std::ptr::null_mut();
        SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut id, 0, None).map_err(bad(p))?;
        let r = SHOpenFolderAndSelectItems(id, None, 0);
        CoTaskMemFree(Some(id as *const _));
        r.map_err(bad(p))
    }
}

/// Hands the files to Windows to drag into other programs. Must run on the window's own thread
/// while the mouse button is down; returns when they are dropped.
pub fn drag_out(paths: &[PathBuf], hwnd: isize) -> Res<bool> {
    use windows::Win32::System::Ole::{OleInitialize, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE};
    let first = paths.first().ok_or_else(|| Fail::new("args", "paths"))?;
    unsafe {
        let _ = OleInitialize(None);
        let (parent, ids) = same_parent(paths, first)?;
        let last: Vec<*const ITEMIDLIST> = ids.iter().map(|i| ILFindLastID(*i) as *const _).collect();
        let r = parent.GetUIObjectOf::<IDataObject>(HWND(hwnd as *mut _), &last, None).and_then(|data| {
            let hw = if hwnd == 0 { None } else { Some(HWND(hwnd as *mut _)) };
            SHDoDragDrop(hw, &data, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK)
        });
        free_ids(&ids);
        r.map(|e| e.0 != 0).map_err(bad(first))
    }
}

unsafe fn free_ids(ids: &[*mut ITEMIDLIST]) {
    for id in ids {
        CoTaskMemFree(Some(*id as *const _));
    }
}
/// The shell works on items of one folder at a time.
unsafe fn same_parent(paths: &[PathBuf], first: &Path) -> Res<(IShellFolder, Vec<*mut ITEMIDLIST>)> {
    let mut ids: Vec<*mut ITEMIDLIST> = vec![];
    for p in paths.iter().filter(|p| p.parent() == first.parent()) {
        let w = shell_path(p);
        let mut id: *mut ITEMIDLIST = std::ptr::null_mut();
        if SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut id, 0, None).is_ok() && !id.is_null() {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        return Err(Fail::at("notfound", first));
    }
    match SHBindToParent::<IShellFolder>(ids[0], None) {
        Ok(f) => Ok((f, ids)),
        Err(e) => {
            free_ids(&ids);
            Err(bad(first)(e))
        }
    }
}

/// The Windows dialog that chooses a folder, or a file of a `kind`. `None` when the user closes it.
pub fn pick(start: &Path, kind: &str, hwnd: isize) -> Res<Option<PathBuf>> {
    unsafe {
        let run = || -> windows::core::Result<Option<PathBuf>> {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let what = match kind {
                "image" => FOS_FILEMUSTEXIST,
                "icon" => FOS_FILEMUSTEXIST,
                _ => FOS_PICKFOLDERS,
            };
            d.SetOptions(d.GetOptions()? | what | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR)?;
            let name = windows::core::HSTRING::from(if kind == "icon" { "*.ico" } else { "*.png;*.jpg;*.jpeg;*.bmp" });
            if what == FOS_FILEMUSTEXIST {
                d.SetFileTypes(&[Common::COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(name.as_ptr()) }])?;
            }
            let w = shell_path(start);
            if let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(w.as_ptr()), None) {
                let _ = d.SetFolder(&i);
            }
            match d.Show(if hwnd == 0 { None } else { Some(HWND(hwnd as *mut _)) }) {
                Err(e) if e.code().0 as u32 == 0x8007_04C7 => return Ok(None), // closed by the user
                r => r?,
            }
            let name = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let p = PathBuf::from(String::from_utf16_lossy(name.as_wide()));
            CoTaskMemFree(Some(name.0 as *const _));
            Ok(Some(p))
        };
        com_init();
        run().map_err(bad(start))
    }
}

/// Must run on the window's own thread.
pub fn properties(p: &Path, hwnd: isize) -> Res<()> {
    let w = shell_path(p);
    let ok = unsafe { SHObjectProperties(Some(HWND(hwnd as *mut _)), SHOP_FILEPATH, PCWSTR(w.as_ptr()), PCWSTR::null()) };
    if ok.as_bool() { Ok(()) } else { Err(Fail::at("other", p)) }
}

// --- The system's own right-click menu -------------------------------------------------------

thread_local! {
    static MENU: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
}
/// Submenus such as "Send to" are filled only through these messages.
unsafe extern "system" fn menu_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _id: usize, _d: usize) -> LRESULT {
    if matches!(m, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        let menu = MENU.with(|c| c.borrow().clone());
        if let Some(menu) = menu {
            if let Ok(m3) = menu.cast::<IContextMenu3>() {
                let mut r = LRESULT(0);
                if m3.HandleMenuMsg2(m, w, l, Some(&mut r)).is_ok() {
                    return r;
                }
            } else if let Ok(m2) = menu.cast::<IContextMenu2>() {
                if m2.HandleMenuMsg(m, w, l).is_ok() {
                    return LRESULT(0);
                }
            }
        }
    }
    DefSubclassProc(h, m, w, l)
}

/// Shows it at the mouse for items of one folder. Must run on the window's own thread.
/// Returns true when the user chose something.
pub fn native_menu(paths: &[PathBuf], hwnd: isize, extended: bool) -> Res<bool> {
    let first = paths.first().ok_or_else(|| Fail::new("args", "paths"))?;
    let hwnd = HWND(hwnd as *mut _);
    unsafe {
        let (parent, ids) = same_parent(paths, first)?;
        let run = || -> windows::core::Result<bool> {
            let last: Vec<*const ITEMIDLIST> = ids.iter().map(|i| ILFindLastID(*i) as *const _).collect();
            let menu: IContextMenu = parent.GetUIObjectOf(hwnd, &last, None)?;
            let hm = CreatePopupMenu()?;
            let fl = CMF_NORMAL | CMF_EXPLORE | if extended { CMF_EXTENDEDVERBS } else { 0 };
            menu.QueryContextMenu(hm, 0, 1, 0x7fff, fl).ok()?;
            MENU.with(|c| *c.borrow_mut() = Some(menu.clone()));
            let _ = SetWindowSubclass(hwnd, Some(menu_proc), 0x7d, 0);
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let c = TrackPopupMenuEx(hm, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, pt.x, pt.y, hwnd, None).0;
            let _ = RemoveWindowSubclass(hwnd, Some(menu_proc), 0x7d);
            MENU.with(|c| *c.borrow_mut() = None);
            if c > 0 {
                let i = CMINVOKECOMMANDINFOEX {
                    cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                    fMask: SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE,
                    hwnd,
                    lpVerb: PCSTR((c - 1) as usize as *const u8),
                    lpVerbW: PCWSTR((c - 1) as usize as *const u16),
                    nShow: SW_SHOWNORMAL.0,
                    ptInvoke: pt,
                    ..Default::default()
                };
                menu.InvokeCommand(&i as *const _ as *const CMINVOKECOMMANDINFO)?;
            }
            let _ = DestroyMenu(hm);
            Ok(c > 0)
        };
        let r = run();
        free_ids(&ids);
        r.map_err(bad(first))
    }
}
