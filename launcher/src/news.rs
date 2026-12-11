//! The News box (1.5.21): a short plain text file, news.md at the root of the launcher's repository, read at start and
//! every few minutes while the launcher is open. It is shown as text only: nothing in it is run, downloaded or opened,
//! and links in it are not clickable. The request carries no player data (only the launcher's version as the agent).
//! Offline, not found, empty, too big or not text: there is no news, and the box is hidden.
//!
//! Test switch: DT_LAUNCHER_NEWS_FILE=<path> reads the news from that file instead of the web (an empty or missing
//! file shows no box). DT_LAUNCHER_NEWS_URL=<url> reads it from another address.

use std::io::Read;
use std::time::Duration;

pub const NEWS_URL: &str = "https://raw.githubusercontent.com/Componentopierce/dirttown-launcher/main/news.md";
/// Bigger than this and the file is not shown at all.
pub const MAX_BYTES: usize = 16 * 1024;
/// How often the open launcher reads the news again.
pub const EVERY: Duration = Duration::from_secs(5 * 60);
/// At most this many lines are kept, each at most LINE_CHARS characters.
const MAX_LINES: usize = 40;
const LINE_CHARS: usize = 300;

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// "# Title" or "## Title"
    Head(String),
    /// a line that starts with a date, as "2026-12-11" or "Dec 11"
    Date(String),
    /// "- text" or "* text"
    Bullet(String),
    Text(String),
    /// one blank line between blocks
    Gap,
}

/// The news as lines, or None when there is nothing to show.
pub fn parse(text: &str) -> Option<Vec<Line>> {
    if text.len() > MAX_BYTES {
        return None;
    }
    let mut out: Vec<Line> = Vec::new();
    for raw in text.lines() {
        let l = clean(raw);
        let t = l.trim();
        if matches!(t, "-" | "*" | "•") {
            continue; // an empty bullet
        }
        let line = if t.is_empty() {
            Line::Gap
        } else if let Some(h) = t.strip_prefix('#') {
            let h = h.trim_start_matches('#').trim();
            if h.is_empty() { continue } else if is_date(h) { Line::Date(h.to_string()) } else { Line::Head(h.to_string()) }
        } else if let Some(b) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).or_else(|| t.strip_prefix("• ")) {
            let b = b.trim();
            if b.is_empty() { continue }
            Line::Bullet(b.to_string())
        } else if is_date(t) {
            Line::Date(t.to_string())
        } else {
            Line::Text(t.to_string())
        };
        // no gap first, no two gaps in a row
        if line == Line::Gap && out.last().map_or(true, |x| *x == Line::Gap) {
            continue;
        }
        out.push(line);
        if out.len() >= MAX_LINES {
            break;
        }
    }
    while out.last() == Some(&Line::Gap) {
        out.pop();
    }
    if out.is_empty() { None } else { Some(out) }
}

/// One line as plain text: markdown links become their words, emphasis marks and control characters go, and a
/// long line is cut.
fn clean(raw: &str) -> String {
    let mut s = String::with_capacity(raw.len());
    let chars: Vec<char> = raw.chars().filter(|c| !c.is_control() || *c == '\t').map(|c| if c == '\t' { ' ' } else { c }).collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        // [words](address) -> words; an image ![words](address) -> words
        if c == '[' || (c == '!' && chars.get(i + 1) == Some(&'[')) {
            let start = if c == '!' { i + 2 } else { i + 1 };
            if let Some(close) = (start..chars.len()).find(|&k| chars[k] == ']') {
                if chars.get(close + 1) == Some(&'(') {
                    if let Some(end) = (close + 2..chars.len()).find(|&k| chars[k] == ')') {
                        s.extend(&chars[start..close]);
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        if c == '*' || c == '`' || (c == '_' && (chars.get(i + 1) == Some(&'_') || i == 0 || chars.get(i.wrapping_sub(1)) == Some(&' ') || i + 1 == chars.len() || chars.get(i + 1) == Some(&' '))) {
            // emphasis marks, but a "- " bullet's star stays for parse() to see
            if !(c == '*' && i == first_word(&chars) && chars.get(i + 1) == Some(&' ')) {
                i += 1;
                continue;
            }
        }
        s.push(c);
        i += 1;
    }
    if s.chars().count() > LINE_CHARS {
        s = s.chars().take(LINE_CHARS - 3).collect::<String>() + "...";
    }
    s
}
fn first_word(chars: &[char]) -> usize {
    chars.iter().position(|c| !c.is_whitespace()).unwrap_or(0)
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
/// "2026-12-11 ...", "2026/12/11", "12/11/2026", "Dec 11", "December 11, 2026"
fn is_date(t: &str) -> bool {
    let b = t.as_bytes();
    let digits = |r: std::ops::Range<usize>| r.clone().all(|k| b.get(k).is_some_and(|c| c.is_ascii_digit()));
    if digits(0..4) && matches!(b.get(4), Some(b'-' | b'/' | b'.')) && digits(5..6) {
        return true;
    }
    if digits(0..1) && t.split(['/', '-']).take(3).count() == 3 && t.split_whitespace().next().is_some_and(|w| w.chars().all(|c| c.is_ascii_digit() || "/-".contains(c))) {
        return true;
    }
    let low = t.to_ascii_lowercase();
    MONTHS.iter().any(|m| low.starts_with(m) && low[3..].trim_start_matches(|c: char| c.is_ascii_alphabetic()).trim_start().starts_with(|c: char| c.is_ascii_digit()))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(5)).timeout(Duration::from_secs(10)).redirects(0).build()
}

/// The news text, or None (offline, not found, empty, too big, not text). Blocks: call it off the UI thread.
pub fn fetch() -> Option<String> {
    if let Some(f) = std::env::var_os("DT_LAUNCHER_NEWS_FILE") {
        let mut buf = Vec::new();
        std::fs::File::open(f).ok()?.take(MAX_BYTES as u64 + 1).read_to_end(&mut buf).ok()?;
        return text_of(buf);
    }
    let url = std::env::var("DT_LAUNCHER_NEWS_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| NEWS_URL.to_string());
    let r = agent().get(&url).set("User-Agent", &format!("DirtTownLauncher/{}", env!("CARGO_PKG_VERSION"))).call().ok()?;
    if r.status() != 200 {
        return None;
    }
    let mut buf = Vec::new();
    r.into_reader().take(MAX_BYTES as u64 + 1).read_to_end(&mut buf).ok()?;
    text_of(buf)
}
fn text_of(buf: Vec<u8>) -> Option<String> {
    if buf.len() > MAX_BYTES {
        return None;
    }
    let s = String::from_utf8(buf).ok()?;
    let s = s.trim_start_matches('\u{feff}');
    if s.trim().is_empty() { None } else { Some(s.to_string()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn news_reads_heads_dates_bullets_and_plain_words() {
        let n = parse("\n# Server night Friday\n\n2026-12-11\n- New: **the Cat 6090**\n* Fixed: `buckets`\n\n\nJoin us on [Discord](https://example.com/x) at 8 PM.\n\n").unwrap();
        assert_eq!(n, vec![
            Line::Head("Server night Friday".into()),
            Line::Gap,
            Line::Date("2026-12-11".into()),
            Line::Bullet("New: the Cat 6090".into()),
            Line::Bullet("Fixed: buckets".into()),
            Line::Gap,
            Line::Text("Join us on Discord at 8 PM.".into()),
        ]);
        assert_eq!(parse("## Dec 11, 2026").unwrap(), vec![Line::Date("Dec 11, 2026".into())]);
        assert_eq!(parse("December 12 - 1.5.21 is out").unwrap(), vec![Line::Date("December 12 - 1.5.21 is out".into())]);
        assert_eq!(parse("1.5.21 is out").unwrap(), vec![Line::Text("1.5.21 is out".into())]);
        assert_eq!(parse("Decals are fixed").unwrap(), vec![Line::Text("Decals are fixed".into())]);
        assert_eq!(parse("snake_case_name stays").unwrap(), vec![Line::Text("snake_case_name stays".into())]);
        // control characters go, a long line is cut
        let n = parse(&format!("a\u{7}b {}", "x".repeat(500))).unwrap();
        let Line::Text(t) = &n[0] else { panic!() };
        assert!(t.starts_with("ab x") && t.ends_with("...") && t.chars().count() == 300);
    }

    #[test]
    fn no_news_when_empty_too_big_or_not_text() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("  \n\n \t\n"), None);
        assert_eq!(parse("#\n- \n"), None);
        assert_eq!(parse(&"a".repeat(MAX_BYTES + 1)), None);
        assert_eq!(text_of(vec![0xff, 0xfe, 0x00]), None);
        assert_eq!(text_of(b"   \n".to_vec()), None);
        assert_eq!(text_of(vec![b'a'; MAX_BYTES + 1]), None);
        assert_eq!(text_of("\u{feff}# Hi".as_bytes().to_vec()).as_deref(), Some("# Hi"));
        // at most MAX_LINES lines
        assert_eq!(parse(&"- x\n".repeat(100)).unwrap().len(), MAX_LINES);
    }

    #[test]
    fn the_test_file_switch_supplies_the_news() {
        let dir = std::env::temp_dir().join(format!("dtl_news_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("news.md");
        std::fs::write(&f, "# Hello\n- one").unwrap();
        // env is process-wide: only this test sets it
        std::env::set_var("DT_LAUNCHER_NEWS_FILE", &f);
        assert_eq!(fetch().as_deref(), Some("# Hello\n- one"));
        std::fs::write(&f, "").unwrap();
        assert_eq!(fetch(), None);
        std::fs::write(&f, vec![b'a'; MAX_BYTES + 10]).unwrap();
        assert_eq!(fetch(), None);
        std::fs::remove_file(&f).unwrap();
        assert_eq!(fetch(), None);
        std::env::remove_var("DT_LAUNCHER_NEWS_FILE");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
