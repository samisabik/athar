//! A sound's kind: what its name says narrows the choice, and its sound picks among the rest.

use super::lab;
use crate::library::kinds::{kind_of, named_kinds, NAMED};
use crate::library::store::EMB_DIM;
use crate::library::CATEGORIES;

fn kind(name: &str) -> usize {
    CATEGORIES.iter().position(|c| c.0 == name).unwrap()
}

fn named(words: &str) -> Vec<&'static str> {
    named_kinds(words).into_iter().map(|i| CATEGORIES[i].0).collect()
}

/// One vector per kind, each along its own axis, so a sound's vector can favour any of them.
fn axes() -> Vec<Vec<f32>> {
    (0..CATEGORIES.len()).map(|i| (0..EMB_DIM).map(|k| if k == i { 1.0 } else { 0.0 }).collect()).collect()
}

fn sounding_like(weights: &[(&str, f32)]) -> Vec<f32> {
    let mut v = vec![0.0; EMB_DIM];
    for (name, w) in weights {
        v[kind(name)] = *w;
    }
    v
}

#[test]
fn a_name_says_which_kinds_a_sound_can_be() {
    assert_eq!(named("nb_snare_02.wav drums/night bus kit"), ["Snare"]);
    assert_eq!(named("808_g_01.wav bass/808s"), ["Bass", "808"]);
    assert_eq!(named("kick01.wav"), ["Kick"]);
    assert_eq!(named("closed hi-hat 3.wav hats"), ["Hi-hat"]);
    assert_eq!(named("take_me_higher.wav vocals/hooks"), ["Vocal"]);
    assert_eq!(named("that_one.wav takes"), [] as [&str; 0]);
    assert_eq!(named("rhythm_ace_120bpm_f.wav drums/rhythm ace"), [] as [&str; 0]);
}

#[test]
fn every_named_kind_is_a_kind() {
    for (name, words) in NAMED {
        assert!(CATEGORIES.iter().any(|c| c.0 == *name), "{name} is not a kind");
        assert!(!words.is_empty(), "{name} has no words");
    }
}

#[test]
fn the_sound_picks_among_the_kinds_its_name_says() {
    let cats = axes();
    let hit = sounding_like(&[("Percussion", 0.9), ("Snare", 0.5), ("Kick", 0.2)]);
    assert_eq!(kind_of(&cats, &hit, "thing.wav"), Some(kind("Percussion")));
    assert_eq!(kind_of(&cats, &hit, "nb_snare_02.wav"), Some(kind("Snare")));
    assert_eq!(kind_of(&cats, &hit, "kick_snare_layer.wav"), Some(kind("Snare")));
    assert_eq!(kind_of(&[], &hit, "nb_snare_02.wav"), None);
}

#[test]
fn a_renamed_sound_takes_the_kind_its_new_name_says() {
    let l = lab();
    let names = CATEGORIES.iter().map(|c| c.0.to_string()).collect();
    assert!(l.lib.categories.set((names, axes())).is_ok());
    let p = l.add("thing.wav", 7);
    let before = l.by_name()[0]["category"].clone();
    assert_ne!(before, "Snare");
    let renamed = l.lib.rename(&p, "snare thing").unwrap();
    let after = l.by_name();
    assert_eq!(after[0]["path"], renamed.as_str());
    assert_eq!(after[0]["category"], "Snare");
}
