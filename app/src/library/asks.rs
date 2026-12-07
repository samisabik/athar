//! What the words of a search ask for besides a description: a tempo ("124 bpm") and a key
//! ("in F minor"). Both are taken out of the words, so the rest describes the sound. A sound
//! is in a key when its name states that key, or, for a name that states none, when its
//! detected pitch is that note.

/// The tempos a search can ask for, in beats per minute.
const TEMPOS: std::ops::RangeInclusive<u32> = 40..=250;
/// How far from the tempo asked a sound's tempo can be, in beats per minute.
pub(super) const TEMPO_WITHIN: f64 = 2.0;

/// A key: its note as a pitch class (C is 0), and whether it is minor when that is known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Key {
    pub(super) class: u8,
    pub(super) minor: Option<bool>,
}

#[derive(Debug, PartialEq)]
pub(super) struct Asks {
    /// The words left once the tempo and the key are taken out.
    pub(super) words: String,
    pub(super) tempo: Option<f64>,
    pub(super) key: Option<Key>,
}

/// A note name ("f", "bb", "c#") as a pitch class, and whether it has a sharp sign, which no
/// everyday word has. `rest` is what follows the note in the same word.
fn note(word: &str) -> Option<(u8, bool, &str)> {
    let mut chars = word.chars();
    let natural = match chars.next()? {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    Some(match rest.chars().next() {
        Some(c @ ('#' | '♯')) => ((natural + 1) % 12, true, &rest[c.len_utf8()..]),
        Some(c @ ('b' | '♭')) => ((natural + 11) % 12, false, &rest[c.len_utf8()..]),
        _ => (natural, false, rest),
    })
}

fn mode(word: &str) -> Option<bool> {
    match word {
        "minor" | "min" => Some(true),
        "major" | "maj" => Some(false),
        _ => None,
    }
}

/// The tempo and key asked for in the words of a search.
pub(super) fn asks(query: &str) -> Asks {
    let words: Vec<&str> = query.split_whitespace().collect();
    let low: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let mut used = vec![false; words.len()];
    let at = |i: usize| low.get(i).map(String::as_str);

    let mut tempo = None;
    for i in 0..words.len() {
        let (digits, len) = match low[i].strip_suffix("bpm") {
            Some("") => continue,
            Some(d) => (d, 1),
            None if at(i + 1) == Some("bpm") => (low[i].as_str(), 2),
            None => continue,
        };
        let Some(v) = digits.parse::<u32>().ok().filter(|v| digits.len() <= 3 && TEMPOS.contains(v)) else { continue };
        tempo = Some(v as f64);
        used[i..i + len].fill(true);
        if i > 0 && low[i - 1] == "at" {
            used[i - 1] = true;
        }
        break;
    }

    let mut key = None;
    for i in 0..words.len() {
        if used[i] {
            continue;
        }
        let Some((class, sharp, rest)) = note(&low[i]) else { continue };
        // "in", "key" or "key of" before the note says a key is meant.
        let intro = match (i.checked_sub(1).and_then(at), i.checked_sub(2).and_then(at)) {
            (Some("of"), Some("key")) => 2,
            (Some("in" | "key"), _) => 1,
            _ => 0,
        };
        let next_mode = if rest.is_empty() && !used.get(i + 1).copied().unwrap_or(true) { at(i + 1).and_then(mode) } else { None };
        let ends_here = used.get(i + 1).copied().unwrap_or(true);
        let found = match (rest, next_mode) {
            ("", Some(minor)) => Some((Some(minor), 2)),
            // "a" is also a word: "in a cave" names no key, "in a" at the end does.
            ("", None) if sharp || (intro > 0 && (low[i] != "a" || ends_here)) => Some((None, 1)),
            ("m" | "min", None) if sharp || intro > 0 => Some((Some(true), 1)),
            ("maj", None) if sharp || intro > 0 => Some((Some(false), 1)),
            _ => None,
        };
        if let Some((minor, len)) = found {
            key = Some(Key { class, minor });
            used[i - intro..i + len].fill(true);
            break;
        }
    }

    let rest: Vec<&str> = words.iter().zip(&used).filter(|(_, u)| !**u).map(|(w, _)| *w).collect();
    Asks { words: rest.join(" "), tempo, key }
}

/// The key a file name states: a part of the name that is a note with a capital letter,
/// alone or followed by "m", "min" or "maj" and a number ("Gm7", "F#maj", "Bb4"). A leading
/// "A" followed by other words is taken as the article.
pub(super) fn key_in_name(name: &str) -> Option<Key> {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let parts: Vec<&str> = stem.split(|c: char| !c.is_alphanumeric() && c != '#').filter(|p| !p.is_empty()).collect();
    parts.iter().enumerate().find_map(|(i, part)| {
        if !part.starts_with(|c: char| c.is_ascii_uppercase()) || (i == 0 && *part == "A" && parts.len() > 1) {
            return None;
        }
        let low = part.to_lowercase();
        let (class, _, rest) = note(&low)?;
        // The case of what follows the note is kept: "m" is minor and "M" major.
        let rest = &part[part.len() - rest.len()..];
        let (minor, number) = match rest {
            r if r.starts_with("maj") => (Some(false), &r[3..]),
            r if r.starts_with("min") => (Some(true), &r[3..]),
            r if r.starts_with('m') => (Some(true), &r[1..]),
            r if r.starts_with('M') => (Some(false), &r[1..]),
            r => (None, r),
        };
        (number.len() <= 2 && number.chars().all(|c| c.is_ascii_digit())).then_some(Key { class, minor })
    })
}

impl Key {
    /// Whether a sound named `name`, with detected pitch `pitch_hz`, is in this key. A mode
    /// counts only where both the key asked and the name state one.
    pub(super) fn fits(&self, name: &str, pitch_hz: Option<f64>) -> bool {
        match key_in_name(name) {
            Some(named) => named.class == self.class && (self.minor.is_none() || named.minor.is_none() || named.minor == self.minor),
            None => pitch_hz.filter(|hz| *hz > 0.0).is_some_and(|hz| midi_of(hz).rem_euclid(12) as u8 == self.class),
        }
    }
}

/// The MIDI note number nearest a frequency.
pub(super) fn midi_of(hz: f64) -> i64 {
    (12.0 * (hz / 440.0).log2() + 69.0).round_ties_even() as i64
}
