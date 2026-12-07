//! A sound's kind, from its name and its sound. The words in its name and folders say which
//! kinds it can be, and the kind whose description is closest to the sound is chosen among
//! those. A name that says nothing leaves every kind open.

use super::store::dot;
use super::CATEGORIES;

/// The words in a name that stand for a kind. Words with another everyday meaning in a file
/// name ("ride", "rim", "steps") are left out.
pub(super) const NAMED: &[(&str, &[&str])] = &[
    ("Kick", &["kick", "kicks", "kik"]),
    ("Snare", &["snare", "snares", "snr"]),
    ("Clap", &["clap", "claps"]),
    ("Hi-hat", &["hat", "hats", "hihat", "hihats", "hh"]),
    ("Cymbal", &["cymbal", "cymbals", "crash"]),
    ("Tom", &["tom", "toms"]),
    ("Percussion", &["perc", "percs", "percussion", "shaker", "shakers", "conga", "congas", "bongo", "bongos", "tambourine", "rimshot", "cowbell"]),
    ("Drum loop", &["break", "breaks", "breakbeat", "drumloop"]),
    ("Bass", &["bass"]),
    ("808", &["808"]),
    ("Synth lead", &["lead", "leads"]),
    ("Synth pad", &["pad", "pads"]),
    ("Pluck", &["pluck", "plucks"]),
    ("Chord", &["chord", "chords", "stab", "stabs"]),
    ("Keys", &["keys", "piano", "pianos", "rhodes"]),
    ("Guitar", &["guitar", "guitars", "gtr"]),
    ("Strings", &["strings", "violin", "cello"]),
    ("Brass", &["brass", "trumpet", "trombone"]),
    ("Vocal", &["vocal", "vocals", "vox", "voice", "acapella"]),
    ("FX", &["fx", "sfx"]),
    ("Riser", &["riser", "risers", "sweep"]),
    ("Impact", &["impact", "impacts"]),
    ("Texture", &["texture", "textures", "drone", "drones"]),
    ("Foley", &["foley"]),
    ("Birds", &["bird", "birds", "birdsong"]),
    ("Insects", &["insects", "crickets"]),
    ("Water", &["water", "stream", "river", "waves", "sea", "ocean"]),
    ("Rain", &["rain"]),
    ("Wind", &["wind"]),
    ("Thunder", &["thunder"]),
    ("Fire", &["fire", "campfire"]),
    ("Footsteps", &["footsteps"]),
    ("Voices", &["crowd"]),
    ("Traffic", &["traffic", "cars"]),
    ("Machinery", &["engine", "motor"]),
    ("Bells", &["bell", "bells"]),
    ("Doors", &["door", "doors"]),
    ("Metal", &["metal"]),
    ("Wood", &["wood"]),
    ("Paper", &["paper"]),
];

/// The kinds named in `words` (a name and its folders, in lowercase), as indexes into
/// CATEGORIES. A word is a run of letters or a run of digits, so "kick01" names a kick and
/// "that" does not name a hat.
pub(super) fn named_kinds(words: &str) -> Vec<usize> {
    let mut tokens: Vec<&str> = Vec::new();
    let mut start = 0;
    let mut class = 0u8;
    for (i, c) in words.char_indices().chain([(words.len(), ' ')]) {
        let now = if c.is_alphabetic() { 1 } else if c.is_ascii_digit() { 2 } else { 0 };
        if now != class {
            if class != 0 {
                tokens.push(&words[start..i]);
            }
            start = i;
            class = now;
        }
    }
    CATEGORIES
        .iter()
        .enumerate()
        .filter(|(_, c)| NAMED.iter().any(|(name, ws)| *name == c.0 && ws.iter().any(|w| tokens.contains(w))))
        .map(|(i, _)| i)
        .collect()
}

/// The kind of a sound with vector `emb` and name `words`, as an index into `cats`, the
/// vectors of the kinds' descriptions. None before the descriptions are embedded.
pub(super) fn kind_of(cats: &[Vec<f32>], emb: &[f32], words: &str) -> Option<usize> {
    let named = named_kinds(words);
    let open = |i: &usize| named.is_empty() || named.contains(i);
    (0..cats.len()).filter(open).map(|i| (i, dot(emb, &cats[i]))).max_by(|a, b| a.1.total_cmp(&b.1)).map(|best| best.0)
}
