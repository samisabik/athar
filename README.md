<p align="center">
  <img src="docs/hero.png" alt="Athar. Hum it in words." width="100%">
</p>

# Athar

Athar is a sound library for Mac. Point it at your sample folders, type what you want to hear, and it finds the sounds that match. Then edit them, layer them, and export a kit for your sampler.

Everything runs on your Mac. Your sounds stay on your disk and the search works offline.

## Find sounds by describing them

Type "deep punchy kick", "rain on a window" or "warm pad" and Athar ranks your whole library by how close each sound is. The search runs on CLAP (Contrastive Language-Audio Pretraining), an AI model trained on sounds paired with their descriptions. It has learned what a "punchy kick" or "rain" sounds like, so it compares your words with the audio itself.

Add a tempo or a key to the words, as in "drum loop at 120 bpm" or "bass in G", and the list keeps the sounds at that tempo or in that key.

The sound you pick opens in a card above the list, with its outline, tags, a note and a rating. From the card, one button lists the 50 sounds closest to that sound. Drag a sound from the list into your DAW or Finder and it arrives as its file. Tags and ratings show in every row, so the kicks you marked last year are easy to spot.

![A search for "deep punchy kick" with the best match open in its card](docs/search.png)

## See your library as a map

The Map lays out every sound by how it sounds. Each dot is one sound, and each group carries the name of its family: drums in one region, bass in another, field recordings in a third. Zoom in and click around to browse by ear.

![The Map of a library of 181 sounds, with groups named Drums, Bass, Synth, Nature and Instruments](docs/map.png)

## Edit without fear

The editor works on a copy, so your original files are never changed. Trim, fade, normalize, change speed or pitch, tune a sound to a note, make it loop, remove clicks and noise, or slice a recording into separate hits.

Seven effects come built in: parametric EQ, compressor, maximizer, saturation, attack and tail shaping, lo-fi and noise reduction. You hear every change as you move a control, and one switch compares the edit with the original.

![A drum machine loop in the editor with the compressor open](docs/editor.png)

New to audio? Click the cat. It explains what the open effect does and what each control is for, in plain language.

## Layer sounds in the Arranger

Drag sounds onto named lanes, line them up, set levels and fades, and loop the result. The sounds of a project sit beside the lanes, ready to drag in. Save mix writes what you hear as one new file.

![The Arranger with rain, piano, drums, sub and voice on five lanes](docs/arranger.png)

## Discover new sounds

Search Creative Commons samples from inside the app: Openverse, which lists sounds from Freesound and Wikimedia Commons, and Freesound itself with your own key. Play a result as it arrives, and add it with the plus. A sound you add is downloaded into the project you choose, with its licence and source link saved in its note.

![Discover listing kick drum samples found on Openverse](docs/discover.png)

## Build a kit for your sampler

A project collects the sounds for a track or a kit in a folder of its own, as copies, so the library stays untouched. The Pads view lays a project out on the pads of an SP-404MKII, sixteen to a bank.

![A project of sixteen sounds laid out on the pads of bank A](docs/pads.png)

Export copies the project's files to a folder under names you choose, or writes an SP-404MKII project to the SD card with every sound on its pad.

![Exporting a project as an SP-404MKII project](docs/export.png)

## And also

- **Recorder** captures takes from your microphone or audio interface, ready to trim and save.
- **Watched folders** pick up new files as you add them.
- Reads WAV, AIFF, FLAC, MP3, OGG, M4A, AAC and WavPack.

## Install

Athar runs on Apple silicon Macs with macOS 12 or later.

1. Download `Athar.zip` from the [latest release](../../releases/latest).
2. Unzip it and drag Athar to your Applications folder.
3. Open it. The app is not notarized by Apple, so the first launch needs your approval: open System Settings, go to Privacy & Security, and choose Open Anyway.
4. Drop a folder of sounds onto the window. Athar analyses each file once, and search is ready when it finishes.

## From source

The app is Rust with a [Tauri](https://tauri.app) window. `core/` holds decoding, search and audio processing, `app/` the macOS app built on it, and `app/ui/` the interface the window shows.

You need [Rust](https://rustup.rs), the Tauri CLI (`cargo install tauri-cli`), [uv](https://docs.astral.sh/uv/) to export the search model once, and Node.js for the interface's type checks.

1. Export the search model into `build/`: `uv run packaging/export_model.py`, then `uv run packaging/quantize_audio.py`.
2. Build the app with `app/bundle.sh`. It writes `app/target/release/bundle/macos/Athar.app`.
3. Run the checks: `cargo test --release` in `core/` and in `app/`, and `npm install`, then `npm run check` for the interface.

## Licence

Athar is released under the MIT licence, in `LICENSE`. The bundled fonts keep their own licences, in `app/ui/fonts/`.
