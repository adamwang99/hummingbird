//! Splits text into sentences and pauses, and turns each sentence into model input numbers.

use crate::vocab::VOCAB;
use uccharan::{Lang, Phonemizer};

/// Longest sentence handed to the model at once, in characters. Longer ones are
/// cut at a comma or a space so that quality does not drift.
const MAX_CHARS: usize = 300;
/// The pause where a sentence was cut only because of its length.
const CUT_PAUSE_MS: u32 = 150;
/// The longest pause that can be asked for: one minute.
const MAX_PAUSE_MS: u32 = 60_000;
/// Text copied from a PDF breaks its lines in the middle of a sentence. A line of
/// at least this length goes on when the next one starts with a small letter.
const WRAPPED_LINE: usize = 40;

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

/// Silence that is added without being asked for, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pauses {
    pub sentence: u32,
    pub paragraph: u32,
}

impl Default for Pauses {
    fn default() -> Self {
        Self {
            sentence: 200,
            paragraph: 500,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Speech(String),
    /// Silence in milliseconds.
    Pause(u32),
}

/// A piece and its place in the text, counted in characters.
///
/// The usual pauses take no place: they start and end where the speech before
/// them ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub piece: Piece,
    pub start: usize,
    pub end: usize,
}

/// The parts from the one that holds the character at `place` on, so reading
/// begins with a whole sentence.
pub fn from_place(mut parts: Vec<Part>, place: usize) -> Vec<Part> {
    let first = parts.iter().position(|p| p.end > place);
    parts.split_off(first.unwrap_or(parts.len()))
}

/// Speech and silence without their places.
pub fn pieces(text: &str, pauses: Pauses) -> Vec<Piece> {
    parts(text, pauses).into_iter().map(|p| p.piece).collect()
}

/// What follows a part of the text.
#[derive(Clone, Copy, PartialEq)]
enum End {
    Sentence,
    Paragraph,
    /// The sentence goes on: it was only too long for one go.
    Cut,
}

/// Turns text into speech and silence, in order.
///
/// `[nghỉ 0.5s]`, `[pause 2s]`, `<break:500ms>` and `<break time="1.5s"/>` stand
/// for exactly that much silence, in place of the usual pause.
pub fn parts(text: &str, pauses: Pauses) -> Vec<Part> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<Part> = Vec::new();
    // The usual pause after the last speech, not yet written down.
    let mut usual = 0;
    let say = |from: usize, to: usize, usual: &mut u32, out: &mut Vec<Part>| {
        for sentence in split(&chars[from..to]) {
            if *usual > 0 {
                let place = out.last().map_or(0, |p| p.end);
                out.push(Part {
                    piece: Piece::Pause(*usual),
                    start: place,
                    end: place,
                });
            }
            out.push(Part {
                piece: Piece::Speech(sentence.text),
                start: from + sentence.start,
                end: from + sentence.end,
            });
            *usual = match sentence.followed_by {
                End::Sentence => pauses.sentence,
                End::Paragraph => pauses.paragraph,
                End::Cut => pauses.sentence.min(CUT_PAUSE_MS),
            };
        }
    };
    let mut start = 0;
    let mut i = 0;
    while i < chars.len() {
        match pause_mark(&chars[i..]) {
            Some((length, ms)) => {
                say(start, i, &mut usual, &mut out);
                out.push(Part {
                    piece: Piece::Pause(ms),
                    start: i,
                    end: i + length,
                });
                usual = 0;
                i += length;
                start = i;
            }
            None => i += 1,
        }
    }
    say(start, chars.len(), &mut usual, &mut out);
    out
}

/// Reads a pause mark at the start of `chars`: its length and milliseconds.
fn pause_mark(chars: &[char]) -> Option<(usize, u32)> {
    let close = match chars.first()? {
        '[' => ']',
        '<' => '>',
        _ => return None,
    };
    let length = chars.iter().take(40).position(|c| *c == close)? + 1;
    let inside: String = chars[1..length - 1].iter().collect();
    let inside = inside.to_lowercase();
    let inside = inside.trim();
    let value = if close == ']' {
        // The second spelling has its accent as a character of its own.
        let rest = ["pause", "nghỉ", "nghi\u{309}", "nghi"]
            .iter()
            .find_map(|word| inside.strip_prefix(word))?;
        rest.trim_start().trim_start_matches(':')
    } else {
        let rest = inside.strip_prefix("break")?.trim_start();
        let value = match rest.strip_prefix(':') {
            Some(value) => value,
            None => rest.strip_prefix("time")?.trim_start().strip_prefix('=')?,
        };
        value.trim_end_matches('/')
    };
    let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
    let (number, scale) = if let Some(number) = value.strip_suffix("ms") {
        (number, 1.0)
    } else if let Some(number) = value.strip_suffix('s') {
        (number, 1000.0)
    } else {
        (value, 1000.0)
    };
    let number = number.trim();
    if !number.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let ms = number.replace(',', ".").parse::<f64>().ok()? * scale;
    Some((length, ms.min(MAX_PAUSE_MS as f64) as u32))
}

struct Sentence {
    text: String,
    start: usize,
    end: usize,
    followed_by: End,
}

/// Splits text into sentences. Parts with nothing to read are dropped.
fn split(chars: &[char]) -> Vec<Sentence> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut line = 0;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let mut end = i + 1;
        let split = match c {
            // Windows ends a line with both: the second one counts.
            '\r' if chars.get(end) == Some(&'\n') => false,
            '\n' | '\r' => {
                let wrapped = i - line >= WRAPPED_LINE
                    && chars.get(end).is_some_and(|c| c.is_lowercase());
                line = end;
                if !wrapped {
                    push(&mut out, chars, start, i);
                    if let Some(last) = out.last_mut() {
                        last.followed_by = End::Paragraph;
                    }
                    start = end;
                }
                false
            }
            '.' | '!' | '?' | '…' => {
                while end < chars.len() && matches!(chars[end], '.' | '!' | '?' | '…') {
                    end += 1;
                }
                let run = end - i;
                while end < chars.len() && is_closer(chars[end]) {
                    end += 1;
                }
                if run == 1 && c == '.' {
                    stop_ends_sentence(chars, start, i, end)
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
            push(&mut out, chars, start, end);
            start = end;
        }
        i = end;
    }
    push(&mut out, chars, start, chars.len());
    out
}

fn push(out: &mut Vec<Sentence>, chars: &[char], mut start: usize, end: usize) {
    while end - start > MAX_CHARS {
        let window = &chars[start..start + MAX_CHARS];
        let cut = window
            .iter()
            .rposition(|c| matches!(c, ',' | ';' | ':' | '—'))
            .filter(|&p| p > MAX_CHARS / 3)
            .or_else(|| window.iter().rposition(|c| c.is_whitespace()))
            .filter(|&p| p > 0)
            .map_or(MAX_CHARS, |p| p + 1);
        push_whole(out, chars, start, start + cut, End::Cut);
        start += cut;
    }
    push_whole(out, chars, start, end, End::Sentence);
}

fn push_whole(
    out: &mut Vec<Sentence>,
    chars: &[char],
    mut start: usize,
    mut end: usize,
    followed_by: End,
) {
    if !chars[start..end].iter().any(|c| c.is_alphanumeric()) {
        return;
    }
    while chars[start].is_whitespace() {
        start += 1;
    }
    while chars[end - 1].is_whitespace() {
        end -= 1;
    }
    let text = chars[start..end]
        .iter()
        .filter(|c| **c != '\r')
        .map(|c| if c.is_whitespace() { ' ' } else { *c })
        .collect();
    out.push(Sentence {
        text,
        start,
        end,
        followed_by,
    });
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

/// Letters that English text practically never has: the Vietnamese ones and all
/// other alphabets, but not signs such as ™. Pause marks do not count.
pub fn looks_foreign(text: &str) -> bool {
    let foreign = |c: char| {
        matches!(c, 'ă' | 'Ă' | 'đ' | 'Đ' | 'ơ' | 'Ơ' | 'ư' | 'Ư')
            || c >= '\u{400}'
                && c.is_alphabetic()
                && !matches!(c, '\u{2000}'..='\u{2fff}' | '\u{fb00}'..='\u{fb06}')
    };
    pieces(text, Pauses::default())
        .iter()
        .any(|p| matches!(p, Piece::Speech(s) if s.chars().any(foreign)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sentences(text: &str) -> Vec<String> {
        let speech = |p| match p {
            Piece::Speech(s) => Some(s),
            Piece::Pause(_) => None,
        };
        let all = pieces(text, Pauses::default());
        all.into_iter().filter_map(speech).collect()
    }

    fn say(text: &str) -> Piece {
        Piece::Speech(text.to_string())
    }

    #[test]
    fn every_part_knows_its_place() {
        let text = "  “One.” Twó 😀 is.\r\n\r\n[nghỉ 1s] Three goes on";
        let chars: Vec<char> = text.chars().collect();
        let at = |p: &Part| chars[p.start..p.end].iter().collect::<String>();
        let all = parts(text, Pauses::default());
        let places: Vec<String> = all.iter().map(at).collect();
        assert_eq!(places, ["“One.”", "", "Twó 😀 is.", "[nghỉ 1s]", "Three goes on"]);
        assert_eq!(all[1].start, all[0].end);
    }

    #[test]
    fn reading_from_a_place_begins_with_its_whole_sentence() {
        let text = "One is. Two is. [nghỉ 1s] Three is.";
        let from = |place: usize| -> Vec<Piece> {
            let rest = from_place(parts(text, Pauses::default()), place);
            rest.into_iter().map(|p| p.piece).collect()
        };
        assert_eq!(from(0), pieces(text, Pauses::default()));
        assert_eq!(from(3), from(0));
        // Just after a sentence, in the gap, and inside the next one.
        for place in [7, 8, 11] {
            assert_eq!(from(place)[0], say("Two is."), "{place}");
        }
        assert_eq!(from(15), [Piece::Pause(1000), say("Three is.")]);
        assert_eq!(from(text.chars().count()), []);
        assert_eq!(from(9999), []);
    }

    #[test]
    fn usual_pauses_follow_the_settings() {
        let pauses = Pauses {
            sentence: 300,
            paragraph: 900,
        };
        assert_eq!(
            pieces("One. Two.\r\n\r\nThree", pauses),
            [
                say("One."),
                Piece::Pause(300),
                say("Two."),
                Piece::Pause(900),
                say("Three")
            ]
        );
        let none = Pauses {
            sentence: 0,
            paragraph: 0,
        };
        assert_eq!(pieces("One.\nTwo.", none), [say("One."), say("Two.")]);
    }

    #[test]
    fn a_mark_is_the_exact_pause_and_is_never_read() {
        for (mark, ms) in [
            ("[nghỉ 0.5s]", 500),
            ("[nghi\u{309} 0,5s]", 500),
            ("[Nghỉ: 2]", 2000),
            ("[pause 300ms]", 300),
            ("<break:500ms>", 500),
            ("<break time=\"1.5s\"/>", 1500),
            ("<BREAK time = '2s' />", 2000),
            ("[nghỉ 999s]", MAX_PAUSE_MS),
        ] {
            let expected = [say("One."), Piece::Pause(ms), say("Two.")];
            for text in [
                format!("One. {mark} Two."),
                format!("One.\n{mark}\n\nTwo."),
                format!("One.{mark}Two."),
            ] {
                assert_eq!(pieces(&text, Pauses::default()), expected, "{text:?}");
            }
        }
        assert_eq!(
            pieces("[nghỉ 1s] Wait [nghỉ 1s][nghỉ 2s] here [nghỉ 3s]", Pauses::default()),
            [
                Piece::Pause(1000),
                say("Wait"),
                Piece::Pause(1000),
                Piece::Pause(2000),
                say("here"),
                Piece::Pause(3000)
            ]
        );
    }

    #[test]
    fn other_brackets_stay_text() {
        for text in ["a [note 5] b", "a [pause] b", "a < b > c", "x[1] <break> y", "[nghỉ -1s] z", "[pause infs]"] {
            assert_eq!(pieces(text, Pauses::default()), [say(text)]);
        }
    }

    #[test]
    fn wrapped_lines_are_joined_but_lists_are_not() {
        let line = "This line was copied from a page and it goes";
        assert_eq!(
            sentences(&format!("{line}\r\non over here. Next.")),
            [format!("{line} on over here."), "Next.".to_string()]
        );
        assert_eq!(sentences("apples\npears"), ["apples", "pears"]);
        assert_eq!(sentences(&format!("{line}\n\non")), [line, "on"]);
    }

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

    #[test]
    fn other_languages_are_noticed_and_english_is_not() {
        assert!(looks_foreign("Xin chào bạn"));
        assert!(looks_foreign("Привет"));
        assert!(!looks_foreign("Eﬃcient ﬁles™ at 300 K"));
        assert!(!looks_foreign("Wait. [nghỉ 2s] Go on."));
        assert!(!looks_foreign("A café, naïve “quotes” and 5 °C"));
    }
}
