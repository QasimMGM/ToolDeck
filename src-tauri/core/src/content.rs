//! The text inside files, for the search in their content.

use crate::query::fold;
use std::fs::File;
use std::io::Read;
use std::path::Path;

const MAX_TEXT: u64 = 30 << 20;
const MAX_ZIP: u64 = 200 << 20;
const MAX_PART: u64 = 60 << 20;

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Kind {
    Text,
    Office,
    /// Read by the interface, which has a PDF reader that knows Arabic.
    Pdf,
}

pub fn kind(name: &str) -> Option<Kind> {
    let ext = name.rsplit_once('.')?.1;
    if ["docx", "docm", "xlsx", "xlsm", "pptx", "pptm", "ppsx", "odt", "ods", "odp"].contains(&ext) {
        return Some(Kind::Office);
    }
    if ext == "pdf" {
        return Some(Kind::Pdf);
    }
    const TEXT: &str = " txt md log ini cfg conf srt vtt nfo reg inf csv tsv js mjs ts jsx tsx json html htm css xml yml yaml toml rs py c h cpp hpp cs java kt go php rb sh bat cmd ps1 psm1 sql lua vue svelte vbs eml svg tex properties gradle ";
    (TEXT.split(' ').any(|t| t == ext) && !ext.is_empty()).then_some(Kind::Text)
}

/// Folded text of a file, or nothing when it can not be read.
pub fn read(p: &Path, k: Kind) -> Option<String> {
    let size = p.metadata().ok()?.len();
    match k {
        Kind::Text if size <= MAX_TEXT => {
            let v = crate::text::read_text(p, MAX_TEXT).ok()?;
            Some(fold(v["text"].as_str()?))
        }
        Kind::Office if size <= MAX_ZIP => office(p),
        _ => None,
    }
}

fn office(p: &Path) -> Option<String> {
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(File::open(p).ok()?)).ok()?;
    let names: Vec<String> = z.file_names().flatten().map(|n| n.into_owned()).collect();
    let mut out = String::new();
    for n in names {
        let sheet = n.starts_with("xl/worksheets/") && n.ends_with(".xml");
        let want = sheet
            || n == "content.xml"
            || n == "xl/sharedStrings.xml"
            || (n.ends_with(".xml") && ["word/document", "word/header", "word/footer", "word/footnotes", "word/endnotes", "word/comments", "ppt/slides/slide", "ppt/notesSlides/notes", "xl/comments"].iter().any(|s| n.starts_with(s)));
        if !want {
            continue;
        }
        let Ok(f) = z.by_name(&n) else { continue };
        let mut b = vec![];
        if f.take(MAX_PART).read_to_end(&mut b).is_err() {
            continue;
        }
        xml(&String::from_utf8_lossy(&b), sheet, &mut out);
        out.push('\n');
    }
    Some(fold(&out))
}

/// Text without the tags. One word is often cut into several runs, so tags leave no gap, except
/// where a paragraph, a cell or a line ends.
fn xml(s: &str, sheet: bool, out: &mut String) {
    let mut shared = false;
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        if !(sheet && shared) {
            unescape(&rest[..i], out);
        }
        let Some(j) = rest[i..].find('>') else { return };
        let tag = &rest[i + 1..i + j];
        let name = tag.trim_start_matches('/').split([' ', '/']).next().unwrap_or("");
        if sheet && name == "c" {
            // The number in such a cell is a place in the shared texts, not something to find.
            shared = !tag.starts_with('/') && tag.contains("t=\"s\"");
        }
        let end = tag.starts_with('/') || tag.ends_with('/');
        if (end && matches!(name, "w:p" | "a:p" | "text:p" | "text:h" | "c" | "si" | "w:br" | "a:br" | "w:tab" | "text:s" | "text:tab" | "text:line-break")) && !out.ends_with(' ') {
            out.push(' ');
        }
        rest = &rest[i + j + 1..];
    }
}
fn unescape(s: &str, out: &mut String) {
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let Some(j) = rest[i..].find(';').filter(|j| *j < 12) else {
            out.push('&');
            rest = &rest[i + 1..];
            continue;
        };
        let e = &rest[i + 1..i + j];
        match e {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ => {
                let n = e.strip_prefix("#x").and_then(|h| u32::from_str_radix(h, 16).ok()).or_else(|| e.strip_prefix('#').and_then(|d| d.parse().ok()));
                out.extend(n.and_then(char::from_u32));
            }
        }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
}

#[cfg(test)]
mod tests {
    #[test]
    fn texts_from_xml() {
        let mut o = String::new();
        super::xml("<w:p><w:r><w:t>Con</w:t></w:r><w:r><w:t xml:space=\"preserve\">tract &amp; عق&#1583;</w:t></w:r></w:p><w:p><w:t>two</w:t></w:p>", false, &mut o);
        assert_eq!(o.trim(), "Contract & عقد two");
        o.clear();
        super::xml("<row><c r=\"A1\" t=\"s\"><v>77</v></c><c r=\"B1\"><v>1250</v></c><c t=\"inlineStr\"><is><t>hi</t></is></c></row>", true, &mut o);
        assert_eq!(o.trim(), "1250 hi");
    }
}
