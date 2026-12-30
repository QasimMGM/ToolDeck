//! Office files as PDF, made by the Office programs on this computer, for the preview only.
//!
//! The original is never opened: Office gets a copy. Results are kept in a cache folder, so the
//! second look at a file is instant.

use crate::err::{Fail, Res};
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::Mutex;

const MAX_FILE: u64 = 150 << 20;
const MAX_CACHE: u64 = 400 << 20;

pub struct Office {
    dir: PathBuf,
    one: Mutex<()>,
    latest: AtomicU64,
}

fn program(p: &Path) -> Option<&'static str> {
    Some(match p.extension()?.to_str()?.to_lowercase().as_str() {
        "doc" | "docx" | "docm" | "rtf" | "odt" => "word",
        "xls" | "xlsx" | "xlsm" | "xlsb" | "ods" => "excel",
        "ppt" | "pptx" | "pptm" | "pps" | "ppsx" | "odp" => "powerpoint",
        _ => return None,
    })
}

fn head(p: &Path) -> [u8; 4] {
    let mut b = [0; 4];
    let _ = fs::File::open(p).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut b));
    b
}

impl Office {
    pub fn new(dir: PathBuf) -> Self {
        Office { dir, one: Mutex::new(()), latest: AtomicU64::new(0) }
    }

    pub fn pdf(&self, src: &Path) -> Res<PathBuf> {
        let app = program(src).ok_or_else(|| Fail::at("args", src))?;
        let m = fs::metadata(src).map_err(|e| Fail::io(&e, src))?;
        if m.len() > MAX_FILE {
            return Err(Fail::at("previewbig", src));
        }
        // A new-style file that is really an old-style container is one with a password.
        let new_style = src.extension().is_some_and(|e| e.to_string_lossy().to_lowercase().ends_with(['x', 'm']) || e.eq_ignore_ascii_case("xlsb"));
        if new_style && head(src) == [0xD0, 0xCF, 0x11, 0xE0] {
            return Err(Fail::at("previewlocked", src));
        }
        let mut h = DefaultHasher::new();
        (src, m.len(), m.modified().ok()).hash(&mut h);
        let key = format!("{:016x}", h.finish());
        let out = self.dir.join(format!("{key}.pdf"));
        if out.exists() {
            return Ok(out);
        }
        // Office makes one at a time. When the user has moved on to another file, this one gives up.
        let me = self.latest.fetch_add(1, SeqCst) + 1;
        let _turn = self.one.lock().unwrap_or_else(|e| e.into_inner());
        if self.latest.load(SeqCst) != me {
            return Err(Fail::new("cancelled", ""));
        }
        if out.exists() {
            return Ok(out);
        }
        fs::create_dir_all(&self.dir).map_err(|e| Fail::io(&e, &self.dir))?;
        self.trim();
        let ext = src.extension().unwrap_or_default().to_string_lossy();
        let copy = self.dir.join(format!("{key}.{ext}"));
        let part = self.dir.join(format!("{key}.part.pdf"));
        fs::copy(src, &copy).map_err(|e| Fail::io(&e, src))?;
        crate::fsutil::clear_readonly(&copy);
        let r = convert(app, &copy, &part);
        let _ = fs::remove_file(&copy);
        let r = r.and_then(|_| fs::rename(&part, &out).map_err(|e| Fail::io(&e, &out)));
        let _ = fs::remove_file(&part);
        r.map(|_| out).map_err(|mut f| {
            f.path = src.to_string_lossy().into();
            f
        })
    }

    /// The oldest previews go first when the cache grows too large.
    fn trim(&self) {
        let mut v: Vec<_> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.metadata().ok().map(|m| (m.modified().ok(), m.len(), e.path())))
            .collect();
        v.sort();
        let mut sum: u64 = v.iter().map(|x| x.1).sum();
        for (_, n, p) in v {
            if sum <= MAX_CACHE {
                break;
            }
            if fs::remove_file(p).is_ok() {
                sum -= n;
            }
        }
    }
}

/// Paths travel in variables, never inside the script text. Macros are off, and a wrong password is
/// given on purpose, so that a locked file fails at once instead of asking behind the scenes.
/// PowerPoint has one copy for everybody: it is closed only when it was not already running.
#[cfg(any(windows, test))]
pub fn script(app: &str) -> String {
    let (exe, id, body) = match app {
        "word" => (
            "WINWORD",
            "Word.Application",
            // Word takes its arguments by reference, and PowerShell may refuse plain values for that.
            // `W` asks Word directly, without PowerShell's own check of the arguments.
            "function W($o,$n,[object[]]$v) { [System.__ComObject].InvokeMember($n,[Reflection.BindingFlags]::InvokeMethod,$null,$o,$v) }; \
             try { $a.DisplayAlerts=0; $a.AutomationSecurity=3 } catch { }; \
             try { $d=W $a.Documents 'Open' @([string]$in,$false,$true,$false,'?') } catch { $d=$a.Documents.Open($in,$false,$true,$false,'?') }; \
             try { [void](W $d 'ExportAsFixedFormat' @([string]$out,17)) } catch { [void](W $d 'SaveAs2' @([string]$out,17)) }; \
             try { [void](W $d 'Close' @(0)) } catch { }; try { [void](W $a 'Quit' @(0)) } catch { $a.Quit() }",
        ),
        "excel" => (
            "EXCEL",
            "Excel.Application",
            "$a.DisplayAlerts=$false; $a.AutomationSecurity=3; $m=[Type]::Missing; $d=$a.Workbooks.Open($in,0,$true,$m,'?'); \
             try { $d.ExportAsFixedFormat(0,$out,0,$false,$false,1,40) } catch { $d.ExportAsFixedFormat(0,$out) }; \
             $d.Close($false); $a.Quit()",
        ),
        _ => (
            "POWERPNT",
            "PowerPoint.Application",
            "$a.AutomationSecurity=3; $d=$a.Presentations.Open($in,-1,0,0); $d.SaveAs($out,32); $d.Close(); \
             if ($old.Count -eq 0) { $a.Quit() }",
        ),
    };
    format!(
        "$ErrorActionPreference='Stop'; try {{ [Console]::OutputEncoding=New-Object Text.UTF8Encoding $false }} catch {{ }}; $in=$env:TD_IN; $out=$env:TD_OUT; \
         $old=@(Get-Process {exe} -ErrorAction SilentlyContinue | ForEach-Object {{ $_.Id }}); \
         try {{ $a=New-Object -ComObject {id} }} catch {{ exit 3 }}; \
         Get-Process {exe} -ErrorAction SilentlyContinue | Where-Object {{ $old -notcontains $_.Id }} | ForEach-Object {{ 'pid ' + $_.Id }}; \
         try {{ {body} }} catch {{ [Console]::Error.WriteLine($_.Exception.GetBaseException().Message); \
         try {{ if ('{exe}' -ne 'POWERPNT' -or $old.Count -eq 0) {{ $a.Quit() }} }} catch {{ }}; exit 4 }}; exit 0"
    )
}

#[cfg(all(windows, not(feature = "faketrash")))]
fn convert(app: &str, src: &Path, out: &Path) -> Res<()> {
    use std::io::{BufRead, BufReader, Read};
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    const NO_WINDOW: u32 = 0x0800_0000;
    let sys = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32");
    let other = |e: std::io::Error| Fail::new("previewfail", &e.to_string());
    let mut c = Command::new(sys.join("WindowsPowerShell\\v1.0\\powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script(app)])
        .env("TD_IN", src)
        .env("TD_OUT", out)
        .creation_flags(NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(other)?;
    let so = c.stdout.take().unwrap();
    let pids = std::sync::Arc::new(Mutex::new(Vec::<String>::new()));
    let p2 = pids.clone();
    std::thread::spawn(move || {
        for l in BufReader::new(so).lines().map_while(Result::ok) {
            if let Some(n) = l.trim().strip_prefix("pid ") {
                p2.lock().unwrap().push(n.to_string());
            }
        }
    });
    let mut se = c.stderr.take().unwrap();
    let errs = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = se.read_to_end(&mut b);
        String::from_utf8_lossy(&b).trim().to_string()
    });
    let end = Instant::now() + Duration::from_secs(90);
    let st = loop {
        if let Some(s) = c.try_wait().map_err(other)? {
            break s;
        }
        if Instant::now() > end {
            // Only the Office copy that this preview started.
            let _ = c.kill();
            for p in pids.lock().unwrap().iter() {
                let _ = Command::new(sys.join("taskkill.exe")).args(["/F", "/PID", p]).creation_flags(NO_WINDOW).status();
            }
            return Err(Fail::new("previewslow", ""));
        }
        std::thread::sleep(Duration::from_millis(60));
    };
    match st.code() {
        Some(0) if out.exists() => Ok(()),
        Some(0) => Err(Fail::new("previewfail", "no PDF was made")),
        Some(3) => Err(Fail::new("nooffice", "")),
        _ => Err(Fail::new("previewfail", &errs.join().unwrap_or_default())),
    }
}

/// Tests: a ready PDF plays the part of Office.
#[cfg(any(not(windows), feature = "faketrash"))]
fn convert(_app: &str, src: &Path, out: &Path) -> Res<()> {
    std::thread::sleep(std::time::Duration::from_millis(300));
    match std::env::var_os("TD_FAKEPDF") {
        Some(p) => fs::copy(p, out).map(|_| ()).map_err(|e| Fail::io(&e, src)),
        None => Err(Fail::new("nooffice", "")),
    }
}

#[cfg(test)]
mod tests {
    /// Writes the scripts out when asked, so that they can be tried with a stand-in for Office.
    #[test]
    fn scripts() {
        for a in ["word", "excel", "powerpoint"] {
            let s = super::script(a);
            assert!(!s.contains('"') && !s.contains('\n') && s.contains("TD_IN"), "{s}");
            if let Some(d) = std::env::var_os("TD_SCRIPTS") {
                std::fs::write(std::path::Path::new(&d).join(format!("{a}.ps1")), s).unwrap();
            }
        }
    }
}
