//! The one window: a start page, the progress, and the end. And the questions.

use crate::text::{arabic, t};
use crate::unpack::{self, wide, Options, Stop, Work, CANCEL, DONE, NOW};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx, DATE_SHORTDATE, TIME_NOSECONDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static OVER: Mutex<Option<Result<u32, Stop>>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);
const ENDED: u32 = WM_APP + 1;
const HIDE: u32 = WM_APP + 2;
const OK: usize = 1;
const NO: usize = 2;
const BROWSE: usize = 3;

pub fn owner() -> HWND {
    HWND(WINDOW.load(SeqCst) as *mut _)
}
/// While a program of the archive runs from a temporary folder.
pub fn hide() {
    let w = owner();
    if !w.is_invalid() {
        unsafe {
            let _ = PostMessageW(Some(w), HIDE, WPARAM(0), LPARAM(0));
        }
    }
}

// --- questions ------------------------------------------------------------------------------------

fn ask(title: &str, body: &str, buttons: &[(i32, &str)], check: Option<&str>, warn: bool) -> (i32, bool) {
    // For installing without anybody at the computer.
    if std::env::var_os("SFX_QUIET").is_some() {
        return (2, false);
    }
    let name = HSTRING::from(TITLE.lock().unwrap().as_str());
    let (title, body, check) = (HSTRING::from(title), HSTRING::from(body), check.map(HSTRING::from));
    let texts: Vec<HSTRING> = buttons.iter().map(|b| HSTRING::from(b.1)).collect();
    let b: Vec<TASKDIALOG_BUTTON> = buttons.iter().zip(&texts).map(|(b, x)| TASKDIALOG_BUTTON { nButtonID: b.0, pszButtonText: PCWSTR(x.as_ptr()) }).collect();
    let mut c = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: owner(),
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW | if arabic() { TDF_RTL_LAYOUT } else { TASKDIALOG_FLAGS(0) },
        pszWindowTitle: PCWSTR(name.as_ptr()),
        pszMainInstruction: PCWSTR(title.as_ptr()),
        pszContent: PCWSTR(body.as_ptr()),
        cButtons: b.len() as u32,
        pButtons: b.as_ptr(),
        nDefaultButton: b[0].nButtonID,
        ..Default::default()
    };
    if warn {
        c.Anonymous1.pszMainIcon = TD_WARNING_ICON;
    }
    if let Some(x) = &check {
        c.pszVerificationText = PCWSTR(x.as_ptr());
    }
    let (mut hit, mut on) = (2, BOOL(0));
    unsafe {
        let _ = TaskDialogIndirect(&c, Some(&mut hit), None, Some(&mut on));
    }
    (hit, on.as_bool())
}
static TITLE: Mutex<String> = Mutex::new(String::new());

fn size(n: u64) -> String {
    let (mut v, mut i) = (n as f64, 0);
    while v >= 1000.0 && i < 4 {
        v /= 1024.0;
        i += 1;
    }
    let u = ["B", "KB", "MB", "GB", "TB"][i];
    if i > 0 && v < 100.0 { format!("{v:.1} {u}") } else { format!("{v:.0} {u}") }
}
fn when(s: SystemTime) -> String {
    let d = s.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let n = (d + 11_644_473_600) * 10_000_000;
    let f = FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 };
    let (mut l, mut st) = (FILETIME::default(), SYSTEMTIME::default());
    let (mut a, mut b) = ([0u16; 80], [0u16; 80]);
    unsafe {
        let _ = FileTimeToLocalFileTime(&f, &mut l);
        let _ = windows::Win32::System::Time::FileTimeToSystemTime(&l, &mut st);
        let x = GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, Some(&st), PCWSTR::null(), Some(&mut a), PCWSTR::null());
        let y = GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&st), PCWSTR::null(), Some(&mut b));
        format!("{} {}", String::from_utf16_lossy(&a[..(x - 1).max(0) as usize]), String::from_utf16_lossy(&b[..(y - 1).max(0) as usize]))
    }
}

/// replace, skip or cancel; and whether for all.
pub fn exists(p: &Path, old: &fs::Metadata, new_size: u64, new_time: SystemTime) -> (&'static str, bool) {
    let body = format!("{}\n\n{}: {} · {}\n{}: {} · {}", p.display(), t("old"), size(old.len()), when(old.modified().unwrap_or(UNIX_EPOCH)), t("new"), size(new_size), when(new_time));
    let (b, all) = ask(t("existsq"), &body, &[(10, t("replace")), (11, t("skip")), (2, t("cancel"))], Some(t("all")), false);
    (match b { 10 => "replace", 11 => "skip", _ => "cancel" }, all)
}
pub fn trouble(p: &Path, e: &str) -> (&'static str, bool) {
    let (b, all) = ask(t("failq"), &format!("{}\n\n{e}", p.display()), &[(10, t("retry")), (11, t("skip")), (2, t("cancel"))], Some(t("all")), true);
    (match b { 10 => "retry", 11 => "skip", _ => "cancel" }, all)
}
fn tell(k: &str, more: &str) {
    ask(t(k), more, &[(2, t("close"))], None, true);
}

/// What the end of the work means: the exit code, or nothing to go back to the first page.
fn report(r: &Result<u32, Stop>, can_return: bool) -> Option<i32> {
    match r {
        Ok(0) => Some(0),
        Ok(n) => {
            tell("missq", &n.to_string());
            Some(2)
        }
        Err(Stop::User) => (!can_return).then_some(1),
        Err(Stop::Password) => {
            tell("wrongpw", "");
            None
        }
        Err(Stop::Tell(k, e)) => {
            tell(k, e);
            (!can_return || *k == "damaged" || *k == "afterq").then_some(2)
        }
    }
}

// --- the window ---------------------------------------------------------------------------------------

struct Page {
    o: Options,
    w: HWND,
    dpi: i32,
    font: HFONT,
    title_font: HFONT,
    label: HWND,
    path: HWND,
    browse: HWND,
    pw_label: HWND,
    pw: HWND,
    bar: HWND,
    note: HWND,
    ok: HWND,
    no: HWND,
    height: i32,
    finished: bool,
    dir: PathBuf,
    code: i32,
}
static mut PAGE: Option<Page> = None;
/// Only the thread of the window uses it.
#[allow(static_mut_refs)]
fn page() -> Option<&'static mut Page> {
    unsafe { PAGE.as_mut() }
}

const WIDE: i32 = 520;
const PANEL: i32 = 150;

pub fn main() -> i32 {
    unsafe {
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
    let me = unpack::me();
    let own = me.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    *TITLE.lock().unwrap() = own.clone();
    let Some(o) = unpack::options() else {
        tell("damaged", &own);
        return 2;
    };
    if !o.title.is_empty() {
        *TITLE.lock().unwrap() = o.title.clone();
    }
    let dir = unpack::target(&o);
    // A password has to be typed somewhere, so then the first page always comes.
    if o.mode == 2 && !o.locked {
        let r = unpack::all(&Work { o, dir, pw: String::new() });
        return report(&r, false).unwrap_or(2);
    }
    unsafe { show(o, dir) }
}

fn is_arabic(s: &str) -> bool {
    s.chars().find(|c| c.is_alphabetic()).is_some_and(|c| ('\u{590}'..'\u{900}').contains(&c) || ('\u{fb1d}'..'\u{ff00}').contains(&c))
}

unsafe fn show(o: Options, dir: PathBuf) -> i32 {
    let inst = HINSTANCE(GetModuleHandleW(None).map_or(std::ptr::null_mut(), |h| h.0));
    let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: 8, dwICC: ICC_PROGRESS_CLASS | ICC_STANDARD_CLASSES });
    let dpi = GetDpiForSystem().max(96) as i32;
    let x = |n: i32| n * dpi / 96;
    let class = w!("ToolDeckSfx");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: inst,
        hIcon: LoadIconW(Some(inst), PCWSTR(1 as *const u16)).unwrap_or_default(),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
        lpszClassName: class,
        ..Default::default()
    };
    RegisterClassW(&wc);
    let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
    let ex = if arabic() { WS_EX_LAYOUTRTL } else { WINDOW_EX_STYLE(0) };
    let title = HSTRING::from(TITLE.lock().unwrap().as_str());
    let Ok(win) = CreateWindowExW(ex, class, &title, style, CW_USEDEFAULT, CW_USEDEFAULT, 100, 100, None, None, Some(inst), None) else { return 2 };
    WINDOW.store(win.0 as isize, SeqCst);

    let mut m = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
    let _ = SystemParametersInfoW(SPI_GETNONCLIENTMETRICS, m.cbSize, Some(&mut m as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    let mut lf = m.lfMessageFont;
    lf.lfHeight = -x(14);
    let font = CreateFontIndirectW(&lf);
    lf.lfHeight = -x(17);
    lf.lfWeight = 600;
    let title_font = CreateFontIndirectW(&lf);

    let left = if o.logo.is_empty() { 22 } else { PANEL + 22 };
    let cw = WIDE - left - 22;
    let make = |c: PCWSTR, s: &str, st: u32, ex: u32, r: (i32, i32, i32, i32), id: usize| -> HWND {
        let h = CreateWindowExW(WINDOW_EX_STYLE(ex), c, &HSTRING::from(s), WINDOW_STYLE(st) | WS_CHILD, x(r.0), x(r.1), x(r.2), x(r.3), Some(win), Some(HMENU(id as *mut _)), Some(inst), None).unwrap_or_default();
        SendMessageW(h, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        h
    };
    let vis = WS_VISIBLE.0;
    let tab = WS_TABSTOP.0;
    // In a mirrored window left is right; a text keeps the side of its own language.
    let side = |s: &str| if is_arabic(s) == arabic() { 0u32 } else { 2 };

    let mut y = 20;
    let text = |s: &str, f: HFONT, y: &mut i32, gap: i32| {
        if s.is_empty() {
            return;
        }
        // Each line in the direction of its language, whatever the direction of the window.
        let s = &s.split('\n').map(|l| if l.is_empty() { String::new() } else { format!("{}{l}\u{202c}", if is_arabic(s) { '\u{202b}' } else { '\u{202a}' }) }).collect::<Vec<_>>().join("\n");
        let dc = GetDC(Some(win));
        let old = SelectObject(dc, f.into());
        let mut r = RECT { left: 0, top: 0, right: x(cw), bottom: 0 };
        let mut b: Vec<u16> = s.replace('\n', "\r\n").encode_utf16().collect();
        DrawTextW(dc, &mut b, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
        SelectObject(dc, old);
        ReleaseDC(Some(win), dc);
        let h = r.bottom * 96 / dpi + 2;
        let c = if h <= 260 {
            make(w!("STATIC"), s, vis | side(s) | 0x80, 0, (left, *y, cw, h), 0)
        } else {
            // A long text, such as a licence, scrolls.
            let other = is_arabic(s) != arabic();
            let (st, ex) = if other && !arabic() { (2, WS_EX_RTLREADING.0) } else { (0, 0) };
            let e = make(w!("EDIT"), &s.replace('\n', "\r\n"), vis | st | 0x4 | 0x800 | WS_VSCROLL.0, ex, (left, *y, cw, 260), 0);
            if other && arabic() {
                SetWindowLongPtrW(e, GWL_EXSTYLE, GetWindowLongPtrW(e, GWL_EXSTYLE) & !(WS_EX_LAYOUTRTL.0 as isize));
            }
            e
        };
        SendMessageW(c, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(1)));
        *y += h.min(260) + gap;
    };
    let head = TITLE.lock().unwrap().clone();
    text(&head, title_font, &mut y, 8);
    text(&o.text, font, &mut y, 10);
    y += 4;
    let line = y;
    let label = make(w!("STATIC"), t("folder"), 0x80, 0, (left, y, cw, 20), 0);
    let bw = 92;
    let path = make(w!("EDIT"), &dir.to_string_lossy(), tab | 0x80, WS_EX_CLIENTEDGE.0, (left, y + 22, cw - bw - 8, 27), 0);
    if arabic() {
        // A path reads from the left, in a mirrored window too.
        SetWindowLongPtrW(path, GWL_EXSTYLE, GetWindowLongPtrW(path, GWL_EXSTYLE) & !(WS_EX_LAYOUTRTL.0 as isize) | WS_EX_CLIENTEDGE.0 as isize);
    }
    let _ = SHAutoComplete(path, SHACF_FILESYS_DIRS);
    let browse = make(w!("BUTTON"), t("browse"), tab, 0, (left + cw - bw, y + 21, bw, 29), BROWSE);
    let bar = make(PROGRESS_CLASSW, "", 0x1, 0, (left, y + 27, cw, 14), 0);
    SendMessageW(bar, PBM_SETRANGE32, Some(WPARAM(0)), Some(LPARAM(1000)));
    if !o.temp {
        y += 60;
    }
    let pw_label = make(w!("STATIC"), t("password"), 0, 0, (left, y, cw, 20), 0);
    let pw = make(w!("EDIT"), "", tab | 0x80 | 0x20, WS_EX_CLIENTEDGE.0, (left, y + 22, cw, 27), 0);
    if o.locked {
        y += 60;
    }
    y = y.max(line + 60).max(if o.logo.is_empty() { 0 } else { 170 });
    let note = make(w!("STATIC"), "", vis | 0x80 | 0x4000, 0, (left, y, cw, 20), 0);
    y += 36;
    let go = if !o.after.is_empty() && o.temp { "run" } else if !o.after.is_empty() { "install" } else { "extract" };
    let ok = make(w!("BUTTON"), t(go), tab | vis | 1, 0, (left + cw - 2 * 104 - 8, y, 104, 31), OK);
    let no = make(w!("BUTTON"), t("cancel"), tab | vis, 0, (left + cw - 104, y, 104, 31), NO);
    y += 31 + 20;

    if !o.logo.is_empty() {
        let s = make(w!("STATIC"), "", vis | 0xE | 0x200, 0, (0, 0, PANEL, y), 0);
        if let Some(b) = picture(&o.logo, x(PANEL) as u32, x(y) as u32) {
            // The picture itself must not be mirrored.
            SetWindowLongPtrW(s, GWL_EXSTYLE, GetWindowLongPtrW(s, GWL_EXSTYLE) & !(WS_EX_LAYOUTRTL.0 as isize));
            SendMessageW(s, STM_SETIMAGE, Some(WPARAM(IMAGE_BITMAP.0 as usize)), Some(LPARAM(b.0 as isize)));
        }
    }

    let mut r = RECT { left: 0, top: 0, right: x(WIDE), bottom: x(y) };
    let _ = AdjustWindowRectEx(&mut r, style, false, ex);
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let mut a = RECT::default();
    let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut a as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    let _ = SetWindowPos(win, None, a.left + (a.right - a.left - w) / 2, a.top + (a.bottom - a.top - h).max(0) * 2 / 5, w, h, SWP_NOZORDER);
    let start = o.mode == 0 || o.locked;
    PAGE = Some(Page { o, w: win, dpi, font, title_font, label, path, browse, pw_label, pw, bar, note, ok, no, height: y, finished: false, dir, code: 1 });
    first_page();
    let _ = ShowWindow(win, SW_SHOWNORMAL);
    let _ = SetForegroundWindow(win);
    if !start {
        begin();
    }
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).as_bool() {
        if !IsDialogMessageW(win, &m).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    WINDOW.store(0, SeqCst);
    page().map_or(2, |p| {
        let _ = DeleteObject(p.font.into());
        let _ = DeleteObject(p.title_font.into());
        p.code
    })
}

unsafe fn put(h: HWND, on: bool) {
    let _ = ShowWindow(h, if on { SW_SHOWNA } else { SW_HIDE });
}
unsafe fn write(h: HWND, s: &str) {
    let _ = SetWindowTextW(h, &HSTRING::from(s));
}
unsafe fn read(h: HWND) -> String {
    let n = GetWindowTextLengthW(h);
    let mut b = vec![0u16; n as usize + 1];
    let n = GetWindowTextW(h, &mut b);
    String::from_utf16_lossy(&b[..n as usize])
}

unsafe fn first_page() {
    let Some(p) = page() else { return };
    for h in [p.label, p.path, p.browse] {
        put(h, !p.o.temp);
    }
    put(p.pw_label, p.o.locked);
    put(p.pw, p.o.locked);
    put(p.bar, false);
    put(p.ok, true);
    write(p.label, t("folder"));
    write(p.note, "");
    write(p.no, t("cancel"));
    let _ = EnableWindow(p.no, true);
    let _ = SetFocus(Some(if p.o.locked { p.pw } else { p.ok }));
}

unsafe fn begin() {
    let Some(p) = page() else { return };
    let mut dir = p.dir.clone();
    if !p.o.temp && (p.o.mode == 0 || p.o.locked) {
        let s = read(p.path);
        dir = PathBuf::from(s.trim().trim_matches('"').replace('/', "\\"));
        if !dir.is_absolute() {
            write(p.note, t("badpath"));
            let _ = SetFocus(Some(p.path));
            return;
        }
    }
    let pw = if p.o.locked { read(p.pw) } else { String::new() };
    if p.o.locked && (pw.is_empty() || matches!(unpack::open(&p.o, &pw), Err(Stop::Password))) {
        write(p.note, if pw.is_empty() { "" } else { t("wrongpw") });
        SendMessageW(p.pw, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        let _ = SetFocus(Some(p.pw));
        return;
    }
    p.dir = dir.clone();
    for h in [p.path, p.browse, p.pw_label, p.pw, p.ok] {
        put(h, false);
    }
    put(p.label, true);
    put(p.bar, true);
    write(p.label, "");
    write(p.note, "");
    let _ = SetFocus(Some(p.no));
    CANCEL.store(false, SeqCst);
    DONE.store(0, SeqCst);
    NOW.lock().unwrap().clear();
    BUSY.store(true, SeqCst);
    SetTimer(Some(p.w), 1, 100, None);
    let work = Work { o: p.o.clone(), dir, pw };
    std::thread::spawn(move || {
        let r = unpack::all(&work);
        *OVER.lock().unwrap() = Some(r);
        BUSY.store(false, SeqCst);
        let _ = PostMessageW(Some(owner()), ENDED, WPARAM(0), LPARAM(0));
    });
}

unsafe fn tick() {
    let Some(p) = page() else { return };
    let part = if p.o.total > 0 { (DONE.load(SeqCst) as f64 / p.o.total as f64 * 1000.0) as usize } else { 0 };
    SendMessageW(p.bar, PBM_SETPOS, Some(WPARAM(part.min(1000))), None);
    let now = NOW.lock().unwrap().clone();
    let now = now.rsplit('/').next().unwrap_or("").to_string();
    if read(p.label) != now {
        write(p.label, &now);
    }
    if DONE.load(SeqCst) > 0 {
        write(p.note, &format!("{}%", (part / 10).min(100)));
    }
}

unsafe fn ended() {
    let Some(p) = page() else { return };
    let _ = KillTimer(Some(p.w), 1);
    let Some(r) = OVER.lock().unwrap().take() else { return };
    let start = p.o.mode == 0 || p.o.locked;
    if !IsWindowVisible(p.w).as_bool() && r.is_err() {
        let _ = ShowWindow(p.w, SW_SHOWNORMAL);
    }
    match report(&r, start) {
        None => return first_page(),
        Some(c) => p.code = c,
    }
    // Something was started, or no pages were wanted: nothing more to say.
    if p.code != 0 || !p.o.after.is_empty() || p.o.mode > 0 || p.o.temp {
        let _ = DestroyWindow(p.w);
        return;
    }
    p.finished = true;
    put(p.bar, false);
    write(p.label, t("done"));
    write(p.note, "");
    write(p.ok, t("open"));
    write(p.no, t("close"));
    put(p.ok, true);
    SendMessageW(p.ok, BM_SETSTYLE, Some(WPARAM(BS_PUSHBUTTON as usize)), Some(LPARAM(1)));
    SendMessageW(p.no, BM_SETSTYLE, Some(WPARAM(BS_DEFPUSHBUTTON as usize)), Some(LPARAM(1)));
    let _ = SetFocus(Some(p.no));
}

unsafe fn close() {
    let Some(p) = page() else { return };
    if BUSY.load(SeqCst) {
        // It goes on meanwhile, and may even finish.
        let (b, _) = ask(t("stopq"), t("stopt"), &[(10, t("goon")), (11, t("stop"))], None, false);
        if b == 11 && BUSY.load(SeqCst) {
            CANCEL.store(true, SeqCst);
            let _ = EnableWindow(p.no, false);
        }
        return;
    }
    let _ = DestroyWindow(p.w);
}

unsafe fn choose() {
    let Some(p) = page() else { return };
    let run = || -> windows::core::Result<String> {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR)?;
        let now = PathBuf::from(read(p.path));
        if let Some(q) = now.ancestors().find(|q| q.is_dir()) {
            if let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide(q).as_ptr()), None) {
                let _ = d.SetFolder(&i);
            }
        }
        d.Show(Some(p.w))?;
        let n = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let s = String::from_utf16_lossy(n.as_wide());
        CoTaskMemFree(Some(n.0 as *const _));
        Ok(s)
    };
    if let Ok(s) = run() {
        write(p.path, &s);
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_COMMAND => match w.0 & 0xffff {
            OK => match page() {
                Some(p) if p.finished => {
                    let d = wide(&p.dir);
                    ShellExecuteW(Some(h), w!("open"), PCWSTR(d.as_ptr()), None, None, SW_SHOWNORMAL);
                    let _ = DestroyWindow(h);
                }
                Some(_) if !BUSY.load(SeqCst) => begin(),
                _ => {}
            },
            NO => close(),
            BROWSE => choose(),
            _ => {}
        },
        // What Enter presses.
        DM_GETDEFID => return LRESULT(0x534B_0000 | if page().is_some_and(|p| p.finished) { NO as isize } else { OK as isize }),
        WM_CLOSE => close(),
        WM_TIMER => tick(),
        ENDED => ended(),
        HIDE => {
            let _ = ShowWindow(h, SW_HIDE);
        }
        WM_CTLCOLORSTATIC => {
            // The note under the fields is quieter than the rest.
            let dc = HDC(w.0 as *mut _);
            SetBkColor(dc, COLORREF(0xffffff));
            let quiet = page().is_some_and(|p| l.0 == p.note.0 as isize || l.0 == p.label.0 as isize);
            SetTextColor(dc, COLORREF(if quiet { 0x5f5650 } else { 0x2b2320 }));
            return LRESULT(GetStockObject(WHITE_BRUSH).0 as isize);
        }
        WM_ERASEBKGND => {
            let r = DefWindowProcW(h, m, w, l);
            if let Some(p) = page() {
                // A line above the buttons.
                let dc = HDC(w.0 as *mut _);
                let x = |n: i32| n * p.dpi / 96;
                let left = if p.o.logo.is_empty() { 0 } else { PANEL };
                let b = CreateSolidBrush(COLORREF(0xf8f6f4));
                FillRect(dc, &RECT { left: x(left), top: x(p.height - 62), right: x(WIDE), bottom: x(p.height) }, b);
                let _ = DeleteObject(b.into());
            }
            return r;
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

/// PNG, JPG and what else Windows reads, fitted into the side panel on white.
unsafe fn picture(b: &[u8], w: u32, h: u32) -> Option<HBITMAP> {
    let run = || -> windows::core::Result<HBITMAP> {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let s = f.CreateStream()?;
        s.InitializeFromMemory(b)?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&d.GetFrame(0)?, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let (mut iw, mut ih) = (0, 0);
        c.GetSize(&mut iw, &mut ih)?;
        let (iw, ih) = (iw.max(1) as f64, ih.max(1) as f64);
        // A tall picture fills the panel; others fit in it with a margin.
        let fill = ih / iw >= h as f64 / w as f64 * 0.8;
        let k = if fill { (w as f64 / iw).max(h as f64 / ih) } else { ((w as f64 * 0.84) / iw).min(h as f64 / ih) };
        let (sw, sh) = (((iw * k).round() as u32).max(1), ((ih * k).round() as u32).max(1));
        let z = f.CreateBitmapScaler()?;
        z.Initialize(&c, sw, sh, WICBitmapInterpolationModeFant)?;
        let mut px = vec![0u8; (sw * sh * 4) as usize];
        z.CopyPixels(std::ptr::null(), sw * 4, &mut px)?;
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let out = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        out.fill(255);
        let (ox, oy) = ((w as i64 - sw as i64) / 2, (h as i64 - sh as i64) / 2);
        for y in 0..h as i64 {
            for x in 0..w as i64 {
                let (a, b) = (x - ox, y - oy);
                if a < 0 || b < 0 || a >= sw as i64 || b >= sh as i64 {
                    continue;
                }
                let (i, j) = (((b * sw as i64 + a) * 4) as usize, ((y * w as i64 + x) * 4) as usize);
                let q = 255 - px[i + 3] as u32;
                for n in 0..3 {
                    out[j + n] = (px[i + n] as u32 + q).min(255) as u8;
                }
            }
        }
        Ok(bmp)
    };
    run().ok()
}
