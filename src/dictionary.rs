use std::{collections::HashMap, io::{Cursor, Read}, sync::LazyLock};

/// One line per word: the word, a tab, and its meanings or `=` and the word it is a form of.
static WORDS: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    let mut text = String::new();
    let archive = zip::ZipArchive::new(Cursor::new(include_bytes!("../data/dicionario/en-pt.zip")));
    archive.expect("built in").by_index(0).expect("built in").read_to_string(&mut text).expect("built in");
    text.leak().lines().filter_map(|line| line.split_once('\t')).collect()
});

const ENDINGS: [(&str, &[&str]); 10] = [
    ("ies", &["y"]),
    ("es", &["", "e"]),
    ("s", &[""]),
    ("ied", &["y"]),
    ("ed", &["", "e"]),
    ("ing", &["", "e"]),
    ("ier", &["y"]),
    ("er", &["", "e"]),
    ("est", &["", "e"]),
    ("ly", &[""]),
];

/// The word as the dictionary has it, and its meanings in Portuguese.
pub fn find(word: &str) -> Option<(&'static str, Vec<&'static str>)> {
    let word = word.to_lowercase().replace('’', "'");
    let word = word.trim_end_matches("'s").trim_matches(['\'', '-']);
    let get = |word: &str| {
        let (found, meanings) = WORDS.get_key_value(word)?;
        match meanings.strip_prefix('=') {
            Some(base) => WORDS.get_key_value(base),
            None => Some((found, meanings)),
        }
    };
    let without_ending = || {
        ENDINGS.iter().find_map(|(ending, replacements)| {
            let stem = word.strip_suffix(ending).filter(|stem| stem.len() > 1)?;
            let doubled = || {
                let mut letters = stem.chars().rev();
                (letters.next() == letters.next()).then(|| get(&stem[..stem.len() - 1]))?
            };
            replacements.iter().find_map(|end| get(&format!("{stem}{end}"))).or_else(doubled)
        })
    };
    let (found, meanings) = get(word).or_else(without_ending)?;
    Some((found, meanings.split(" | ").collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_words_and_their_forms() {
        let base = |word: &str| find(word).map(|(base, _)| base);
        assert_eq!(base("Shallow"), Some("shallow"));
        assert_eq!(base("trade-offs"), Some("trade-off"));
        assert_eq!(base("understood"), Some("understand"));
        assert_eq!(base("module’s"), Some("module"));
        assert_eq!(base("dropping"), Some("drop"));
        assert_eq!(base("xyzzyq"), None);
        assert_eq!(base("ção"), None);
        assert!(find("shallow").unwrap().1[0].contains("raso"));
    }
}
