//! A message for the player with its details behind it: the short words are shown, the details (file names, ids,
//! paths) sit in a tooltip or under a fold. One string carries both, so it travels like any other message.

const MORE: char = '\u{1f}';

pub fn with_details(short: &str, details: &str) -> String {
    if details.is_empty() { short.to_string() } else { format!("{short}{MORE}{details}") }
}

/// (what is shown, the details or "")
pub fn split(s: &str) -> (&str, &str) {
    s.split_once(MORE).unwrap_or((s, ""))
}

/// Several messages as one: the shown words in a row, the details in lines behind them.
pub fn join(notes: Vec<String>) -> String {
    let (mut short, mut details) = (Vec::new(), Vec::new());
    for n in &notes {
        let (s, d) = split(n);
        short.push(s.to_string());
        if !d.is_empty() {
            details.push(d.to_string());
        }
    }
    with_details(&short.join(" "), &details.join("\n"))
}

/// For a plain text report or the command line: nothing is hidden there.
pub fn flat(s: &str) -> String {
    s.replace(MORE, " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_stay_behind_the_words_also_after_joining() {
        let a = with_details("Ready.", "a_b");
        let j = join(vec![a, "Done.".to_string(), with_details("Kept.", "c:\\x")]);
        assert_eq!(split(&j), ("Ready. Done. Kept.", "a_b\nc:\\x"));
        assert_eq!(split("Plain."), ("Plain.", ""));
        assert!(!flat(&j).contains(MORE));
    }
}
