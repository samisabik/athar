//! A tempo and a key asked for in the words of a search, and the key a file name states.

use super::lab;
use crate::library::asks::{asks, key_in_name, Key};
use crate::library::search::SearchQuery;

fn key(class: u8, minor: Option<bool>) -> Option<Key> {
    Some(Key { class, minor })
}

fn asked(q: &str) -> (String, Option<f64>, Option<Key>) {
    let a = asks(q);
    (a.words, a.tempo, a.key)
}

#[test]
fn a_tempo_in_the_words_is_asked_for() {
    assert_eq!(asked("drum loop 124 bpm"), ("drum loop".into(), Some(124.0), None));
    assert_eq!(asked("124bpm drum loop"), ("drum loop".into(), Some(124.0), None));
    assert_eq!(asked("dusty break at 90 BPM"), ("dusty break".into(), Some(90.0), None));
    assert_eq!(asked("90 bpm"), ("".into(), Some(90.0), None));
    assert_eq!(asked("124 crickets"), ("124 crickets".into(), None, None));
    assert_eq!(asked("9000 bpm"), ("9000 bpm".into(), None, None));
}

#[test]
fn a_key_in_the_words_is_asked_for() {
    assert_eq!(asked("synth loop in F minor"), ("synth loop".into(), None, key(5, Some(true))));
    assert_eq!(asked("pad in Bb major"), ("pad".into(), None, key(10, Some(false))));
    assert_eq!(asked("bass in G"), ("bass".into(), None, key(7, None)));
    assert_eq!(asked("key of c# piano"), ("piano".into(), None, key(1, None)));
    assert_eq!(asked("piano f#m"), ("piano".into(), None, key(6, Some(true))));
    assert_eq!(asked("a minor guitar"), ("guitar".into(), None, key(9, Some(true))));
    assert_eq!(asked("124 bpm synth loop in f minor"), ("synth loop".into(), Some(124.0), key(5, Some(true))));
}

#[test]
fn everyday_words_are_not_a_key() {
    for q in ["water dripping in a cave", "a kick", "something angry", "bed creak", "e piano", "in the rain"] {
        let a = asks(q);
        assert_eq!((a.words.as_str(), a.key), (q, None), "{q}");
    }
}

#[test]
fn a_file_name_can_state_a_key() {
    assert_eq!(key_in_name("stab_Gm7_04.wav"), key(7, Some(true)));
    assert_eq!(key_in_name("vintage_piano_Cm.flac"), key(0, Some(true)));
    assert_eq!(key_in_name("upright_04_Ab.mp3"), key(8, None));
    assert_eq!(key_in_name("ocarina_Bb4.wav"), key(10, None));
    assert_eq!(key_in_name("808_G_03.wav"), key(7, None));
    assert_eq!(key_in_name("pad F#maj.wav"), key(6, Some(false)));
    assert_eq!(key_in_name("A dog barking.wav"), None);
    assert_eq!(key_in_name("nb_kick_01.wav"), None);
    assert_eq!(key_in_name("Bed creak.wav"), None);
}

#[test]
fn a_search_keeps_the_sounds_at_the_tempo_and_in_the_key_asked() {
    let l = lab();
    for (k, name) in ["loop_124bpm_Fm.wav", "loop_90bpm_Fm.wav", "loop_124bpm_Gm.wav", "loop_125bpm_Fmaj.wav", "hit.wav"].iter().enumerate() {
        l.add(name, k as u64);
    }
    let found = |q: &str| -> Vec<String> {
        let rows = l.lib.find(&SearchQuery { query: Some(q.into()), sort: Some("name".into()), ..Default::default() }).unwrap();
        super::names(rows.as_array().unwrap())
    };
    assert_eq!(found("124 bpm"), ["loop_124bpm_Fm.wav", "loop_124bpm_Gm.wav", "loop_125bpm_Fmaj.wav"]);
    assert_eq!(found("in f minor"), ["loop_124bpm_Fm.wav", "loop_90bpm_Fm.wav"]);
    assert_eq!(found("in f"), ["loop_124bpm_Fm.wav", "loop_125bpm_Fmaj.wav", "loop_90bpm_Fm.wav"]);
    assert_eq!(found("124 bpm in f minor"), ["loop_124bpm_Fm.wav"]);
}
