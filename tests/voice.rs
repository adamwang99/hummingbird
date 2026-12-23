//! Pronunciation and sound against the results of the reference program.

use hummingbird::engine::{Engine, Style, Voice, SAMPLE_RATE};
use hummingbird::text::{Pauses, Piece, Pronouncer};

/// Reads `tests/pronunciation.json`: only strings and whole numbers.
fn cases() -> Vec<(String, String, Vec<i32>)> {
    let json = include_str!("pronunciation.json");
    let string = |part: &str, key: &str| {
        let start = part.find(&format!("\"{key}\": \"")).unwrap() + key.len() + 5;
        let mut out = String::new();
        let mut chars = part[start..].chars();
        loop {
            match chars.next().unwrap() {
                '"' => return out,
                '\\' => out.push(chars.next().unwrap()),
                c => out.push(c),
            }
        }
    };
    json.split("\"text\"")
        .skip(1)
        .map(|part| {
            let part = format!("\"text\"{part}");
            let numbers = &part[part.find("\"ids\": [").unwrap() + 8..];
            let ids = numbers[..numbers.find(']').unwrap()]
                .split(',')
                .map(|n| n.trim().parse().unwrap())
                .collect();
            (string(&part, "text"), string(&part, "ipa"), ids)
        })
        .collect()
}

#[test]
fn pronunciation_matches_the_reference() {
    let pronouncer = Pronouncer::new().unwrap();
    let cases = cases();
    assert_eq!(cases.len(), 7);
    for (text, ipa, ids) in cases {
        assert_eq!(pronouncer.ipa(&text), ipa, "{text}");
        assert_eq!(pronouncer.ids(&text), ids, "{text}");
    }
}

/// `michael-reference.f32` was made by onnxruntime from the original model.
///
/// Only the start is compared sample by sample: the model rounds its own values
/// to 8 bits, so differences of one millionth grow later on, in onnxruntime too.
#[test]
fn sound_matches_onnxruntime() {
    let reference: Vec<f32> = include_bytes!("michael-reference.f32")
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let engine = Engine::new(Style::default()).unwrap();
    let ours = engine
        .render("Thank you so much for coming today!", Voice::Michael)
        .unwrap();
    assert!(ours.len().abs_diff(reference.len()) <= 900);
    let half_second = SAMPLE_RATE as usize / 2;
    let energy = |a: &mut dyn Iterator<Item = f32>| a.map(|x| x as f64 * x as f64).sum::<f64>();
    let signal = energy(&mut reference[..half_second].iter().copied());
    let difference = energy(&mut (0..half_second).map(|i| ours[i] - reference[i]));
    let ratio = 10.0 * (signal / difference).log10();
    assert!(ratio > 40.0, "only {ratio:.1} dB");
}

#[test]
fn whisper_and_speed_change_the_sound_as_intended() {
    let text = "I can't believe you came all this way to see me.";
    let render = |whisper, speed| {
        let engine = Engine::new(Style { whisper, speed }).unwrap();
        engine.render(text, Voice::Heart).unwrap()
    };
    let loudness = |a: &[f32]| {
        10.0 * (a.iter().map(|x| (x * x) as f64).sum::<f64>() / a.len() as f64).log10()
    };
    let normal = render(false, 1.0);
    let whisper = render(true, 1.0);
    let ratio = whisper.len() as f64 / normal.len() as f64;
    assert!((1.0..1.25).contains(&ratio), "whisper length {ratio}");
    let quieter = loudness(&normal) - loudness(&whisper);
    assert!((-3.0..6.0).contains(&quieter), "whisper {quieter:.1} dB quieter");
    let ratio = normal.len() as f64 / render(false, 1.5).len() as f64;
    assert!((1.35..1.65).contains(&ratio), "speed 1.5 gives {ratio}");
}

#[test]
fn every_voice_reads_and_sounds_different() {
    let engine = Engine::new(Style::default()).unwrap();
    let sounds = Voice::ALL.map(|v| engine.render("Good morning.", v).unwrap());
    for (i, sound) in sounds.iter().enumerate() {
        let seconds = sound.len() as f32 / SAMPLE_RATE as f32;
        let loudest = sound.iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!((0.4..2.5).contains(&seconds), "{seconds} s");
        assert!((0.1..=1.2).contains(&loudest), "peak {loudest}");
        assert!(sounds[..i].iter().all(|other| other != sound));
    }
}

#[test]
fn pauses_have_exactly_the_length_asked_for() {
    let engine = Engine::new(Style::default()).unwrap();
    let length = |text: &str| engine.render(text, Voice::Fenrir).unwrap().len();
    let usual = length("One. Two.");
    let second = SAMPLE_RATE as usize;
    assert_eq!(length("One. [nghỉ 2.5s] Two."), usual - second / 5 + second * 5 / 2);
    assert_eq!(length("One. Two. [pause 1s]"), usual + second);
    assert_eq!(length("[nghỉ 5s]"), 0);
}

#[test]
fn stopping_and_empty_text() {
    let engine = Engine::new(Style::default()).unwrap();
    assert!(engine.render(" ... \n", Voice::Michael).unwrap().is_empty());
    let mut calls = 0;
    engine
        .speak("One. Two. Three.", Voice::Michael, Pauses::default(), &mut |_| {
            calls += 1;
            false
        })
        .unwrap();
    assert_eq!(calls, 1);
}

/// A panic would close the app, so nothing people paste may cause one.
#[test]
fn odd_text_does_no_harm() {
    let pronouncer = Pronouncer::new().unwrap();
    let pieces = [
        "Hello", "don't", "'", "\"", "“", "…", ".", "...", "?!", "-", "—", " ", "\t", "\r\n", "\0",
        "$", "€4.50", "£", "%", "3:30", "25:99", "1/2", "0", "007", "1,250", "1,2,3", "3.14.15",
        "99999999999999999999999999999999999999", "-5", "2026", "1st", "23rd", "50s", "'90s", "$1.5m",
        "NASA", "iPhone", "e.g.", "U.S.A.", "a@b.com", "https://a.b/c?d=e#f", "C++", "&", "#1",
        "Xin chào bạn", "đường", "你好", "こんにちは", "Привет", "مرحبا", "नमस्ते", "한국어", "😀", "👨‍👩‍👧",
        "\u{301}", "\u{200b}", "\u{feff}", "\u{fffd}", "\u{10ffff}", "[", "]", "[x](/y/)", "(", ")",
        "/", "\\", "_", "*", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "zxcvbnm", "É", "ß", "ﬁ", "½", "²",
        "[nghỉ 1s]", "[nghỉ", "<break:", "<break:1s>", "[pause 1e9s]", "\n",
    ];
    for piece in pieces {
        pronouncer.ids(piece);
    }
    // Always the same "random" order, so a failure can be repeated.
    let mut seed = 1u64;
    let mut next = |limit: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % limit
    };
    for _ in 0..3000 {
        let count = 1 + next(8);
        let text: String = (0..count).map(|_| pieces[next(pieces.len())]).collect();
        for piece in hummingbird::text::pieces(&text, Pauses::default()) {
            if let Piece::Speech(sentence) = piece {
                pronouncer.ids(&sentence);
            }
        }
    }
    let engine = Engine::new(Style::default()).unwrap();
    let long = "Supercalifragilistic 1234567890123, ".repeat(12);
    for text in ["a", "I", "😀 ok", "Xin chào 你好", &long] {
        let sound = engine.render(text, Voice::Michael).unwrap();
        assert!(sound.iter().all(|s| s.is_finite()), "{text}");
    }
}
