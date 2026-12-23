//! Splits text into sentences and turns each sentence into model input numbers.

use crate::vocab::VOCAB;
use uccharan::{Lang, Phonemizer};

/// Longest sentence handed to the model at once, in characters. Longer ones are
/// cut at a comma or a space so that quality does not drift.
const MAX_CHARS: usize = 300;

/// Abbreviations that never end a sentence.
const ALWAYS_JOIN: &[&str] = &[
    "mr", "mrs", "ms", "dr", "prof", "st", "mt", "ft", "rev", "hon", "gen", "col", "capt", "lt",
    "sgt", "maj", "cmdr", "gov", "sen", "rep", "pres", "vs", "e.g", "i.e", "cf", "fig", "vol",
    "approx", "dept", "est",
];

/// Abbreviations that end a sentence only when a capital letter follows.
const MAYBE_JOIN: &[&str] = &[
    "a.m", "p.m", "etc", "inc", "ltd", "co", "corp", "jr", "sr", "ave", "blvd", "rd", "u.s", "u.k",
    "u.n", "ph.d", "jan", "feb", "mar", "apr", "jun", "jul", "aug", "sep", "sept", "oct", "nov",
    "dec",
];

fn is_closer(c: char) -> bool {
    matches!(c, '"' | '\'' | ')' | ']' | '”' | '’' | '»')
}

/// Whether the full stop at `dot` ends a sentence. `end` is the index just after
/// the stop and any closing quotes.
fn stop_ends_sentence(chars: &[char], start: usize, dot: usize, end: usize) -> bool {
    match chars.get(end) {
        None => return true,
        // "4.50", "example.com", "e.g."
        Some(c) if !c.is_whitespace() => return false,
        _ => {}
    }
    let next = chars[end..].iter().copied().find(|c| !c.is_whitespace());
    let Some(next) = next else { return true };
    let mut from = dot;
    while from > start && !chars[from - 1].is_whitespace() {
        from -= 1;
    }
    let word: String = chars[from..dot]
        .iter()
        .collect::<String>()
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    if ALWAYS_JOIN.contains(&word.as_str()) {
        return false;
    }
    // "No. 5"
    if word == "no" && next.is_ascii_digit() {
        return false;
    }
    // An initial, as in "J. Smith". "I" is far more often the pronoun.
    if word.chars().count() == 1 && word != "i" && chars[dot - 1].is_uppercase() {
        return false;
    }
    if MAYBE_JOIN.contains(&word.as_str()) {
        return next.is_uppercase();
    }
    !next.is_lowercase()
}

/// Splits text into sentences, in order. Parts with nothing to read are dropped.
pub fn sentences(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let mut end = i + 1;
        let split = match c {
            '\n' | '\r' => true,
            '.' | '!' | '?' | '…' => {
                while end < chars.len() && matches!(chars[end], '.' | '!' | '?' | '…') {
                    end += 1;
                }
                let run = end - i;
                while end < chars.len() && is_closer(chars[end]) {
                    end += 1;
                }
                if run == 1 && c == '.' {
                    stop_ends_sentence(&chars, start, i, end)
                } else {
                    // "Wait... what" goes on; "Wait... What" does not.
                    chars.get(end).is_none_or(|c| c.is_whitespace())
                        && !chars[end..]
                            .iter()
                            .find(|c| !c.is_whitespace())
                            .is_some_and(|c| c.is_lowercase())
                }
            }
            _ => false,
        };
        if split {
            push(&mut out, &chars[start..end]);
            start = end;
        }
        i = end;
    }
    push(&mut out, &chars[start..]);
    out
}

fn push(out: &mut Vec<String>, mut part: &[char]) {
    while part.len() > MAX_CHARS {
        let window = &part[..MAX_CHARS];
        let cut = window
            .iter()
            .rposition(|c| matches!(c, ',' | ';' | ':' | '—'))
            .filter(|&p| p > MAX_CHARS / 3)
            .or_else(|| window.iter().rposition(|c| c.is_whitespace()))
            .filter(|&p| p > 0)
            .map_or(MAX_CHARS, |p| p + 1);
        push_whole(out, &part[..cut]);
        part = &part[cut..];
    }
    push_whole(out, part);
}

fn push_whole(out: &mut Vec<String>, part: &[char]) {
    if part.iter().any(|c| c.is_alphanumeric()) {
        out.push(part.iter().collect::<String>().trim().to_string());
    }
}

/// Turns English text into phoneme symbols.
pub struct Pronouncer(Phonemizer);

impl Pronouncer {
    pub fn new() -> Result<Self, String> {
        let phonemizer = Phonemizer::new();
        phonemizer.load_kokoro(include_bytes!("../assets/kokoro-en-us.ucd").to_vec())?;
        Ok(Self(phonemizer))
    }

    pub fn ipa(&self, text: &str) -> String {
        self.0
            .kokoro_english(text, Lang::EnUs)
            .unwrap_or_default()
    }

    /// Model numbers for one sentence, with 0 at both ends. Empty when there is
    /// nothing to say.
    pub fn ids(&self, text: &str) -> Vec<i32> {
        let ids = symbols_to_ids(&self.ipa(text));
        if ids.len() > 2 {
            ids
        } else {
            Vec::new()
        }
    }
}

pub fn symbols_to_ids(ipa: &str) -> Vec<i32> {
    let known = |c: char| VOCAB.iter().find(|v| v.0 == c).map(|v| v.1);
    let mut ids = vec![0];
    ids.extend(ipa.chars().filter_map(known));
    ids.push(0);
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_plain_sentences() {
        assert_eq!(
            sentences("Hello there. How are you? Fine!\nNew line"),
            ["Hello there.", "How are you?", "Fine!", "New line"]
        );
    }

    #[test]
    fn keeps_abbreviations_and_numbers_together() {
        for whole in [
            "Dr. Smith paid $4.50 at 3:30 p.m. on Main St. today.",
            "J. R. Smith owns No. 5 on the list.",
            "Visit example.com, e.g. on Dec. 23rd, to see 18.5 percent.",
            "Wait... what did you say?",
        ] {
            assert_eq!(sentences(whole), [whole]);
        }
    }

    #[test]
    fn abbreviation_can_still_end_a_sentence() {
        assert_eq!(
            sentences("We met at 5 p.m. Then we left."),
            ["We met at 5 p.m.", "Then we left."]
        );
        assert_eq!(sentences("So do I. She left."), ["So do I.", "She left."]);
    }

    #[test]
    fn closing_quotes_stay_with_their_sentence() {
        assert_eq!(
            sentences("“Stop!” He ran. (It was late.) Then quiet."),
            ["“Stop!”", "He ran.", "(It was late.)", "Then quiet."]
        );
    }

    #[test]
    fn nothing_to_read_gives_nothing() {
        assert!(sentences(" \n ... !? \r\n").is_empty());
        assert!(sentences("").is_empty());
    }

    #[test]
    fn long_text_without_stops_is_cut_and_nothing_is_lost() {
        let text = "word ".repeat(400);
        let parts = sentences(&text);
        assert!(parts.iter().all(|p| p.chars().count() <= MAX_CHARS));
        assert_eq!(parts.join(" "), text.trim());
        let solid = "a".repeat(1000);
        assert_eq!(sentences(&solid).concat(), solid);
    }
}
