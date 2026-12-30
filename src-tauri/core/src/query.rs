//! What the user typed in the search box, and how names and texts are compared with it.
//!
//! Letter case is ignored, and so are the Arabic differences that people type loosely:
//! أ إ آ = ا, ى = ي, ة = ه, the vowel marks, the stretching dash, and ٣ = 3.

use memchr::memmem::Finder;

pub fn fold(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => o.push('ا'),
            'ى' | 'ی' => o.push('ي'),
            'ة' => o.push('ه'),
            'ک' => o.push('ك'),
            '\u{0640}' | '\u{064B}'..='\u{0652}' | '\u{0670}' | '\u{200E}' | '\u{200F}' => {}
            '٠'..='٩' => o.push((b'0' + (c as u32 - 0x0660) as u8) as char),
            '۰'..='۹' => o.push((b'0' + (c as u32 - 0x06F0) as u8) as char),
            c if c.is_ascii() => o.push(c.to_ascii_lowercase()),
            c => o.extend(c.to_lowercase()),
        }
    }
    o
}

enum Term {
    Part(Finder<'static>),
    /// With `*` or `?`: the whole name has to fit.
    Glob(Vec<char>),
}

pub struct Query {
    terms: Vec<Term>,
    first: String,
}

impl Query {
    /// Words may stand in any order; "words in quotes" stay together.
    pub fn new(q: &str) -> Query {
        let q = fold(q);
        let mut words = vec![];
        for (i, part) in q.split('"').enumerate() {
            if i % 2 == 1 {
                words.push(part.trim().to_string());
            } else {
                words.extend(part.split_whitespace().map(String::from));
            }
        }
        words.retain(|w| !w.is_empty());
        let first = words.first().cloned().unwrap_or_default();
        let terms = words
            .into_iter()
            .map(|w| if w.contains(['*', '?']) { Term::Glob(w.chars().collect()) } else { Term::Part(Finder::new(w.as_bytes()).into_owned()) })
            .collect();
        Query { terms, first }
    }
    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }
    /// `name` is already folded.
    pub fn name(&self, name: &str) -> bool {
        self.terms.iter().all(|t| match t {
            Term::Part(f) => f.find(name.as_bytes()).is_some(),
            Term::Glob(g) => glob(g, &name.chars().collect::<Vec<_>>()),
        })
    }
    /// Text of a file, folded. A term with `*` is only for names.
    pub fn text(&self, text: &str) -> bool {
        let mut any = false;
        for t in &self.terms {
            if let Term::Part(f) = t {
                any = true;
                if f.find(text.as_bytes()).is_none() {
                    return false;
                }
            }
        }
        any
    }
    /// 0 is the best: the name itself, then names that start with the word, then the others.
    pub fn rank(&self, name: &str) -> u8 {
        match name.strip_prefix(self.first.as_str()) {
            Some(r) if r.is_empty() || r.starts_with('.') => 0,
            Some(_) => 1,
            None => 2,
        }
    }
}

fn glob(p: &[char], s: &[char]) -> bool {
    let (mut i, mut j, mut star, mut from) = (0, 0, None, 0);
    while j < s.len() {
        if i < p.len() && (p[i] == '?' || (p[i] == s[j] && p[i] != '*')) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some(i);
            from = j;
            i += 1;
        } else if let Some(k) = star {
            i = k + 1;
            from += 1;
            j = from;
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        let m = |q: &str, n: &str| Query::new(q).name(&fold(n));
        assert!(m("report 2026", "2026 Annual REPORT.pdf"));
        assert!(!m("\"report 2026\"", "2026 Annual REPORT.pdf"));
        assert!(m("\"annual report\"", "2026 Annual REPORT.pdf"));
        assert!(m("*.pdf", "a.b.PDF") && !m("*.pdf", "a.pdf.txt") && m("a?c*", "abcd") && !m("a?c", "abcd") && m("*", "x"));
        assert!(m("الاجازه", "الإجازة.docx") && m("إجازة", "اجازه") && m("مشروع ٣", "مشـروع 3.txt") && m("علي", "علَى"));
        assert!(m("ÉTÉ", "été"));
        assert_eq!((Query::new("ab").rank("ab.txt"), Query::new("ab").rank("abc"), Query::new("ab").rank("xab")), (0, 1, 2));
        assert!(Query::new("  \" \" ").is_empty());
    }
}
