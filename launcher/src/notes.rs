//! The release notes in the bundled CHANGES.md (1.5.22): read into versions, groups and short bullets for the
//! Release notes page and the Start page's What's new, and written back as the GitHub release text.
//!
//! The file's shape: "## 1.5.21 (2026-12-11)" per version (the date is optional), "### New" group headings, "- " bullets
//! with "  - " details under them, **bold** leads and `key` names (``` `` ` `` ``` for the backtick key itself).

pub const CHANGES: &str = include_str!("../CHANGES.md");

#[derive(Debug, Clone, PartialEq)]
pub struct Bullet {
    pub text: String,
    pub sub: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub title: String,
    pub bullets: Vec<Bullet>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Version {
    pub version: String,
    /// "Dec 11, 2026", from the heading's (2026-12-11); empty when the heading has none.
    pub date: String,
    pub groups: Vec<Group>,
}

impl Version {
    pub fn bullet_count(&self) -> usize {
        self.groups.iter().map(|g| g.bullets.len()).sum()
    }
}

/// A piece of one bullet's text.
#[derive(Debug, Clone, PartialEq)]
pub enum Span {
    Plain(String),
    Bold(String),
    Key(String),
}

/// Every version in `text`, in file order.
pub fn parse(text: &str) -> Vec<Version> {
    let text = text.replace('\r', "");
    let mut out: Vec<Version> = Vec::new();
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            let h = h.trim();
            let (v, rest) = h.split_once(char::is_whitespace).unwrap_or((h, ""));
            out.push(Version { version: v.to_string(), date: nice_date(rest.trim().trim_matches(['(', ')'])), groups: Vec::new() });
            continue;
        }
        let Some(ver) = out.last_mut() else { continue };
        if let Some(g) = line.strip_prefix("### ") {
            ver.groups.push(Group { title: g.trim().to_string(), bullets: Vec::new() });
        } else if let Some(b) = line.strip_prefix("- ") {
            if ver.groups.is_empty() {
                ver.groups.push(Group { title: String::new(), bullets: Vec::new() });
            }
            ver.groups.last_mut().unwrap().bullets.push(Bullet { text: b.trim().to_string(), sub: Vec::new() });
        } else if line.starts_with("  ") && line.trim_start().starts_with("- ") {
            let s = line.trim_start()[2..].trim().to_string();
            match ver.groups.last_mut().and_then(|g| g.bullets.last_mut()) {
                Some(b) => b.sub.push(s),
                None => {}
            }
        }
    }
    out
}

/// "2026-12-11" as "Dec 11, 2026"; anything else as it is.
fn nice_date(d: &str) -> String {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let p: Vec<&str> = d.split('-').collect();
    if let [y, m, day] = p[..] {
        if let (Ok(y), Ok(m), Ok(day)) = (y.parse::<u32>(), m.parse::<usize>(), day.parse::<u32>()) {
            if (1..=12).contains(&m) {
                return format!("{} {day}, {y}", M[m - 1]);
            }
        }
    }
    d.to_string()
}

/// Every bundled version up to `me` (a section for a version not out yet is left out), newest first.
pub fn bundled_upto(me: (u32, u32, u32)) -> Vec<Version> {
    let mut v: Vec<((u32, u32, u32), Version)> = parse(CHANGES).into_iter()
        .filter_map(|x| crate::updater::parse_version(&x.version).map(|n| (n, x)))
        .filter(|(n, _)| *n <= me)
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|(_, x)| x).collect()
}

/// One bundled version, matched exactly ("1.5.2" is not "1.5.21").
pub fn bundled(version: &str) -> Option<Version> {
    parse(CHANGES).into_iter().find(|v| v.version == version)
}

/// A bullet's text in pieces: **bold**, `key`, and plain text between them.
pub fn spans(t: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut rest = t;
    while !rest.is_empty() {
        let (tag, close) = if rest.starts_with("**") {
            ("**", "**")
        } else if rest.starts_with("``") {
            ("``", "``")
        } else if rest.starts_with('`') {
            ("`", "`")
        } else {
            let c = rest.chars().next().unwrap();
            plain.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        };
        let body = &rest[tag.len()..];
        match body.find(close) {
            Some(end) if end > 0 => {
                if !plain.is_empty() {
                    out.push(Span::Plain(std::mem::take(&mut plain)));
                }
                let inner = &body[..end];
                out.push(if tag == "**" { Span::Bold(inner.to_string()) } else { Span::Key(inner.trim().to_string()) });
                rest = &body[end + close.len()..];
            }
            _ => {
                plain.push_str(tag);
                rest = body;
            }
        }
    }
    if !plain.is_empty() {
        out.push(Span::Plain(plain));
    }
    out
}

/// The GitHub release text for `version`: the same groups and bullets as the launcher shows, with the two lines every
/// release starts and ends with.
pub fn github_body(v: &Version) -> String {
    let mut s = String::from("Download **DirtTownLauncher.exe** and open it. It does the rest: it finds Dirt Town, downloads the mods and sets everything up.\n\nAlready have the launcher? Close Dirt Town and open it. It updates itself and installs the new mods on its own.\n");
    for g in &v.groups {
        s.push('\n');
        if !g.title.is_empty() {
            s.push_str(&format!("### {}\n", g.title));
        }
        for b in &g.bullets {
            s.push_str(&format!("- {}\n", b.text));
            for x in &b.sub {
                s.push_str(&format!("  - {x}\n"));
            }
        }
    }
    s.push_str("\nEveryone in an online game should update.\n");
    s
}

#[test]
fn reads_versions_groups_and_details() {
    let v = parse("# x\nintro\n\n## 1.5.22 (2026-12-12)\n### New\n- **A** thing\n  - detail `K`\n- two\n### Fixed\n- three\n\n## 1.5.2\n- loose\n");
    assert_eq!(v.len(), 2);
    assert_eq!(v[0].version, "1.5.22");
    assert_eq!(v[0].date, "Dec 12, 2026");
    assert_eq!(v[0].groups.len(), 2);
    assert_eq!(v[0].groups[0].bullets[0].sub, vec!["detail `K`".to_string()]);
    assert_eq!(v[0].bullet_count(), 3);
    assert_eq!(v[1].date, "");
    assert_eq!(v[1].groups[0].title, "");
}

#[test]
fn spans_split_bold_and_keys() {
    assert_eq!(spans("**Radio:** press `K` or `` ` ``, 2 * 3"), vec![
        Span::Bold("Radio:".into()), Span::Plain(" press ".into()), Span::Key("K".into()), Span::Plain(" or ".into()),
        Span::Key("`".into()), Span::Plain(", 2 * 3".into()),
    ]);
    assert_eq!(spans("a ` lone"), vec![Span::Plain("a ` lone".into())]);
}

#[test]
fn bundled_notes_are_short_and_dated() {
    let all = parse(CHANGES);
    assert!(all.len() > 30);
    for v in &all {
        assert!(crate::updater::parse_version(&v.version).is_some(), "{}", v.version);
        assert!(v.bullet_count() > 0, "{} has no bullets", v.version);
        for g in &v.groups {
            for b in &g.bullets {
                assert!(b.text.split_whitespace().count() <= 22, "{}: long bullet: {}", v.version, b.text);
                assert!(!b.text.contains('\u{2014}'), "em dash in {}", v.version);
                for s in &b.sub {
                    assert!(s.split_whitespace().count() <= 22, "{}: long detail: {s}", v.version);
                }
            }
        }
    }
    // the exact match: 1.5.2 is not 1.5.21
    assert_eq!(bundled("1.5.2").unwrap().version, "1.5.2");
    assert!(bundled("1.5.2").unwrap().groups.iter().any(|g| g.title == "Known issue"));
}
