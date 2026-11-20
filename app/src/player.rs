//! The Discover player. A found sound plays while it arrives from its archive; what has arrived
//! plays again from memory; a point further on is opened there when the archive can send the
//! file from there. A file that cannot be read while it arrives is fetched first.
//!
//! The page names a sound and a point along it. Which stream plays, where it starts and how far
//! it has got are decided here, and `status` tells the page what to show.

use crate::discover::Incoming;
use crate::engine::Engine;
use crate::library::Res;
use crate::sounds::{self, Sound, Sounds};
use crate::stream::{Stream, Writer};
use athar_core::decode::{decode_streaming, StreamResampler};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

/// Found sounds kept while they arrive and for replays. One let go stops arriving.
const STREAMS_KEPT: usize = 2;
/// Why `open` has no stream for a file that cannot be read while it arrives.
const NOT_STREAMED: &str = "not-streamed";
/// A point this close to the end of what a fetched sound holds counts as past it.
const END_MARGIN: f64 = 0.05;
/// Plays that were stopped are remembered this far back, for a stop that overtakes its play.
const STOPPED_KEPT: usize = 8;
const DROPPED: &str = "The connection to the archive dropped";
const PARTIAL: &str = "Long sounds preview their first part, so they start sooner. Click further along the outline to fetch the rest.";

/// Where found sounds come from.
pub trait Archive {
    /// Opens a sound to read it while it arrives, from `start` of the way in (0 to 1) when the
    /// archive and the kind of file allow it.
    fn incoming(&self, url: &str, start: f64) -> Res<Incoming>;
    /// A sound fetched and decoded before it plays: its first part, or with `whole` all that
    /// the player holds of it. Also tells whether more of the sound is left out.
    fn fetched(&self, url: &str, duration: Option<f64>, whole: bool) -> Res<(Arc<Sound>, bool)>;
}

/// A sound that arrives, or has arrived.
#[derive(Clone)]
struct Held {
    url: String,
    stream: Arc<Stream>,
    /// The second of the sound the stream begins at.
    start: f64,
    /// Whether the archive can send the sound from a point further in.
    jumps: bool,
    /// Set when the archive stopped sending before the end, until the page is told.
    dropped: Arc<AtomicBool>,
}

impl Held {
    fn span(&self) -> Span {
        // `done` is read first: once it is set, `filled` no longer moves.
        let done = self.stream.done();
        Span { start: self.start, buffered: self.stream.filled() as f64 / self.stream.rate as f64, done, jumps: self.jumps }
    }
}

/// What a stream holds of its sound, in seconds.
struct Span {
    start: f64,
    buffered: f64,
    done: bool,
    jumps: bool,
}

/// Which of a sound's streams plays second `t` of it, and the second that plays. A stream
/// plays what it holds, and what it will hold when the archive cannot send from further in.
/// With none, a new stream is opened at `t`, unless a stream holds the sound to its end
/// already: then `t` is past the end and the sound plays from its start.
fn choose(spans: &[Span], t: f64) -> (Option<usize>, f64) {
    let covering = |t: f64| {
        let holds = |s: &Span| t >= s.start && (t <= s.start + s.buffered || (!s.done && !s.jumps));
        spans.iter().enumerate().filter(|(_, s)| holds(s)).max_by(|a, b| a.1.start.total_cmp(&b.1.start)).map(|(i, _)| i)
    };
    match covering(t) {
        Some(i) => (Some(i), t),
        None if spans.iter().any(|s| s.done && !s.jumps) => (covering(0.0), 0.0),
        None => (None, t),
    }
}

/// A sound fetched before it plays.
#[derive(Clone)]
struct Fetched {
    key: String,
    seconds: f64,
    /// More of the sound is left out.
    partial: bool,
    /// It was fetched as a whole, not only its first part.
    whole: bool,
}

enum From {
    Stream(Held),
    /// A fetched sound of `seconds`, whose start fell at `t0` on the engine clock.
    Fetched { t0: f64, seconds: f64 },
}

struct Playing {
    id: u64,
    url: String,
    /// The length of the whole sound in seconds, 0 when it is not known.
    length: f64,
    from: From,
}

#[derive(Default)]
struct State {
    /// Least recently played first.
    streams: VecDeque<Held>,
    /// Sounds that have to be fetched before they play.
    unstreamed: HashSet<String>,
    fetched: HashMap<String, Fetched>,
    /// The play the page asked for last, until it is stopped.
    turn: Option<u64>,
    stopped: VecDeque<u64>,
    playing: Option<Playing>,
    told_partial: bool,
}

pub struct Player {
    engine: Arc<Engine>,
    files: Arc<Sounds>,
    st: Mutex<State>,
}

impl Player {
    pub fn new(engine: Arc<Engine>, files: Arc<Sounds>) -> Self {
        Self { engine, files, st: Mutex::default() }
    }

    /// Plays `url` as voice `id`, from `at` of the way along it (0 to 1) or from its start.
    /// `duration` is the sound's length when the archive told it. Whatever played before
    /// stops. Answers whether it plays (a later play or stop may have taken its place) and a
    /// notice to show.
    pub fn play(&self, archive: &dyn Archive, id: u64, url: &str, duration: Option<f64>, at: Option<f64>) -> Res<Value> {
        let duration = duration.filter(|d| *d > 0.0).unwrap_or(0.0);
        let at = at.unwrap_or(0.0).clamp(0.0, 1.0);
        let streamed = {
            let mut st = self.st.lock().unwrap();
            if st.stopped.contains(&id) {
                return Ok(json!({"playing": false}));
            }
            if let Some(p) = st.playing.take() {
                self.engine.stop(p.id, 0.0);
            }
            st.turn = Some(id);
            !st.unstreamed.contains(url)
        };
        if streamed {
            if let Some(playing) = self.play_stream(archive, id, url, duration, at)? {
                return Ok(json!({"playing": playing}));
            }
        }
        self.play_fetched(archive, id, url, duration, at)
    }

    /// Plays `url` while it arrives. None for a file that cannot be read that way.
    fn play_stream(&self, archive: &dyn Archive, id: u64, url: &str, duration: f64, at: f64) -> Res<Option<bool>> {
        let rate = self.engine.rate();
        let (held, t) = {
            let st = self.st.lock().unwrap();
            // A stream made for another output rate is of no use any more.
            let all: Vec<&Held> = st.streams.iter().filter(|h| h.url == url && h.stream.rate == rate).collect();
            let spans: Vec<Span> = all.iter().map(|h| h.span()).collect();
            let whole = spans.iter().find(|s| s.done && s.start == 0.0).map_or(0.0, |s| s.buffered);
            let (i, t) = choose(&spans, at * if duration > 0.0 { duration } else { whole });
            (i.map(|i| all[i].clone()), t)
        };
        let held = match held {
            Some(h) => h,
            None => match open(archive, url, if duration > 0.0 { (t / duration).min(1.0) } else { 0.0 }, duration, rate) {
                Ok(h) => h,
                Err(e) if e == NOT_STREAMED => {
                    self.st.lock().unwrap().unstreamed.insert(url.to_string());
                    return Ok(None);
                }
                Err(e) => return Err(e),
            },
        };
        let mut st = self.st.lock().unwrap();
        st.streams.retain(|h| !Arc::ptr_eq(&h.stream, &held.stream));
        st.streams.push_back(held.clone());
        while st.streams.len() > STREAMS_KEPT {
            if let Some(old) = st.streams.pop_front() {
                old.stream.cancel();
            }
        }
        if st.turn != Some(id) {
            return Ok(Some(false));
        }
        self.engine.play_stream(id, &held.stream, self.engine.now(), (t - held.start).max(0.0))?;
        st.playing = Some(Playing { id, url: url.to_string(), length: duration, from: From::Stream(held) });
        Ok(Some(true))
    }

    /// Plays a file that cannot be read while it arrives: it is fetched, then played.
    fn play_fetched(&self, archive: &dyn Archive, id: u64, url: &str, duration: f64, at: f64) -> Res<Value> {
        let fetch = |whole: bool| -> Res<Fetched> {
            let (sound, partial) = archive.fetched(url, (duration > 0.0).then_some(duration), whole)?;
            let f = Fetched { seconds: sound.seconds(), key: self.files.upload(sound), partial, whole };
            let mut st = self.st.lock().unwrap();
            st.fetched.retain(|_, f| self.files.get(&f.key).is_ok());
            st.fetched.insert(url.to_string(), f.clone());
            Ok(f)
        };
        let kept = self.st.lock().unwrap().fetched.get(url).cloned().filter(|f| self.files.get(&f.key).is_ok());
        let mut f = match kept {
            Some(f) => f,
            None => fetch(false)?,
        };
        let length = if duration > 0.0 { duration } else { f.seconds };
        let mut offset = at * length;
        // The first part of a long sound does not reach a point further on; the rest is fetched.
        if f.partial && !f.whole && offset > f.seconds - END_MARGIN {
            f = fetch(true)?;
        }
        if offset > f.seconds - END_MARGIN {
            offset = 0.0;
        }
        let sound = self.files.get(&f.key)?;
        self.engine.prepare(&sound)?;
        let mut st = self.st.lock().unwrap();
        if st.turn != Some(id) {
            return Ok(json!({"playing": false}));
        }
        let now = self.engine.now();
        self.engine.play(id, &sound, now, offset, None, None, vec![])?;
        st.playing = Some(Playing { id, url: url.to_string(), length, from: From::Fetched { t0: now - offset, seconds: f.seconds } });
        let notice = (f.partial && !f.whole && !std::mem::replace(&mut st.told_partial, true)).then_some(PARTIAL);
        Ok(json!({"playing": true, "notice": notice}))
    }

    /// Stops the play `id`, or whatever plays when no play is named. A stop of an earlier play
    /// leaves a later one alone.
    pub fn stop(&self, id: Option<u64>) {
        let mut st = self.st.lock().unwrap();
        if let Some(id) = id {
            st.stopped.push_back(id);
            if st.stopped.len() > STOPPED_KEPT {
                st.stopped.pop_front();
            }
            if st.turn != Some(id) {
                return;
            }
        }
        st.turn = None;
        if let Some(p) = st.playing.take() {
            self.engine.stop(p.id, 0.0);
        }
    }

    /// Stops, and lets go of the sounds that are arriving, so they stop arriving.
    pub fn close(&self) {
        self.stop(None);
        for h in self.st.lock().unwrap().streams.drain(..) {
            h.stream.cancel();
        }
    }

    /// What the page shows of the sound that plays: its address, how far along it the voice
    /// is (0 to 1; 0 while the sound's length is not known), whether the voice waits for more
    /// to arrive, and an error to tell once. None when nothing plays.
    pub fn status(&self) -> Option<Value> {
        let mut st = self.st.lock().unwrap();
        let p = st.playing.as_ref()?;
        let (second, length, waiting, ended, error) = match &p.from {
            From::Stream(h) => {
                let s = &h.stream;
                let (done, filled, at, rate) = (s.done(), s.filled(), s.at(), s.rate as f64);
                let length = if p.length > 0.0 || !done || h.start > 0.0 { p.length } else { filled as f64 / rate };
                let error = h.dropped.swap(false, Ordering::Relaxed).then_some(DROPPED);
                (h.start + at as f64 / rate, length, !done && at + s.rate as usize / 50 >= filled, done && at >= filled, error)
            }
            From::Fetched { t0, seconds } => {
                let t = self.engine.now() - t0;
                (t, p.length, false, t >= *seconds, None)
            }
        };
        let at = if length > 0.0 { (second / length).clamp(0.0, 1.0) } else { 0.0 };
        let told = json!({"url": p.url, "at": at, "waiting": waiting, "error": error});
        if ended {
            st.playing = None;
        }
        Some(told)
    }
}

/// An archive's answer as the decoder reads it. It ends early once the stream is let go.
struct Arriving {
    body: Mutex<Box<dyn Read + Send>>,
    cancelled: Arc<AtomicBool>,
}

impl Read for Arriving {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Ok(0);
        }
        self.body.get_mut().unwrap_or_else(|e| e.into_inner()).read(buf)
    }
}

/// Opens `url` at `start` of the way in and answers with its stream as soon as the first part
/// is decoded. The rest arrives on a thread of its own.
fn open(archive: &dyn Archive, url: &str, start: f64, duration: f64, rate: u32) -> Res<Held> {
    let inc = archive.incoming(url, start)?;
    let (opened, answer) = channel();
    let url = url.to_string();
    std::thread::spawn(move || fill(inc, url, duration, rate, opened));
    answer.recv().map_err(|_| NOT_STREAMED.to_string())?
}

/// Reads a sound into a stream, to its end or until the stream is let go. `opened` is answered
/// once: with the stream when its first part is decoded, or not at all for a file that cannot
/// be read this way.
fn fill(inc: Incoming, url: String, duration: f64, rate: u32, opened: Sender<Res<Held>>) {
    let cancelled = Arc::new(AtomicBool::new(false));
    let body = Arriving { body: Mutex::new(inc.body), cancelled: cancelled.clone() };
    let mut made: Option<(Held, Writer, StreamResampler, usize)> = None;
    let (mut out, mut pair) = (Vec::new(), Vec::new());
    let read = decode_streaming(body, Some(&inc.ext), &mut |samples, count, sr| {
        if made.is_none() {
            let channels = count.min(2);
            let Ok(resampler) = StreamResampler::new(sr, rate, channels) else { return false };
            let stream = Stream::new(rate, channels, sounds::PREVIEW_MAX_SECONDS * rate as usize, cancelled.clone());
            let held = Held { url: url.clone(), stream: stream.clone(), start: inc.start * duration, jumps: inc.jumps && duration > 0.0, dropped: Arc::default() };
            let _ = opened.send(Ok(held.clone()));
            made = Some((held, Writer::new(stream), resampler, count));
        }
        let Some((held, writer, resampler, first)) = made.as_mut() else { return false };
        // A file that changes its channels on the way keeps playing what fits.
        if count != *first {
            return true;
        }
        // Of more than two channels, the first two play.
        let frames = if count > 2 {
            pair.clear();
            samples.chunks_exact(count).for_each(|f| pair.extend_from_slice(&f[..2]));
            &pair[..]
        } else {
            samples
        };
        out.clear();
        resampler.push(frames, &mut out).is_ok() && writer.push(&out) && !held.stream.cancelled()
    });
    let Some((held, mut writer, mut resampler, _)) = made else { return };
    out.clear();
    if resampler.finish(&mut out).is_ok() {
        writer.push(&out);
    }
    if read.is_err() && !held.stream.cancelled() {
        held.dropped.store(true, Ordering::Relaxed);
    }
    writer.finish();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::wav_bytes;
    use std::sync::mpsc::Receiver;
    use std::time::{Duration, Instant};

    const RATE: u32 = 48_000;

    /// A file that arrives up to `free` bytes, and the rest once its gate is let go.
    struct Gated {
        data: std::io::Cursor<Vec<u8>>,
        free: u64,
        gate: Receiver<()>,
    }

    impl Read for Gated {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let left = self.free.saturating_sub(self.data.position());
            if left == 0 {
                let _ = self.gate.recv();
                self.free = u64::MAX;
                return self.data.read(buf);
            }
            let n = buf.len().min(left as usize);
            self.data.read(&mut buf[..n])
        }
    }

    /// An archive with one file under every address.
    struct Fake {
        bytes: Vec<u8>,
        /// How much of the file arrives before its gate is let go.
        free: u64,
        jumps: bool,
        opened: Mutex<Vec<f64>>,
        fetches: Mutex<Vec<bool>>,
        gates: Mutex<Vec<Sender<()>>>,
    }

    impl Fake {
        fn new(bytes: Vec<u8>, free: u64, jumps: bool) -> Self {
            Self { bytes, free, jumps, opened: Mutex::default(), fetches: Mutex::default(), gates: Mutex::default() }
        }

        /// A WAV of `seconds` whose first `free` seconds arrive at once.
        fn wav(seconds: usize, free: usize, jumps: bool) -> Self {
            let bytes = wav_bytes(&vec![0.5; RATE as usize * seconds], RATE, 32);
            let free = if free >= seconds { u64::MAX } else { (RATE as usize * free * 4) as u64 };
            Self::new(bytes, free, jumps)
        }

        fn release(&self) {
            self.gates.lock().unwrap().clear();
        }
    }

    impl Archive for Fake {
        fn incoming(&self, _: &str, start: f64) -> Res<Incoming> {
            self.opened.lock().unwrap().push(start);
            let (gate, rx) = channel();
            self.gates.lock().unwrap().push(gate);
            let body = Gated { data: std::io::Cursor::new(self.bytes.clone()), free: self.free, gate: rx };
            Ok(Incoming { body: Box::new(body), ext: "wav".into(), start: if self.jumps { start } else { 0.0 }, jumps: self.jumps })
        }

        fn fetched(&self, _: &str, _: Option<f64>, whole: bool) -> Res<(Arc<Sound>, bool)> {
            self.fetches.lock().unwrap().push(whole);
            Ok((Sound::new(vec![vec![0.1; RATE as usize * if whole { 10 } else { 2 }]], RATE), !whole))
        }
    }

    fn player() -> Player {
        Player::new(Engine::silent(), Arc::new(Sounds::default()))
    }

    fn until(what: &str, f: impl Fn() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed() < Duration::from_secs(10), "waited too long for {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn at(p: &Player) -> f64 {
        p.status().unwrap()["at"].as_f64().unwrap()
    }

    fn span(start: f64, buffered: f64, done: bool, jumps: bool) -> Span {
        Span { start, buffered, done, jumps }
    }

    #[test]
    fn the_stream_that_holds_a_point_plays_it() {
        // Nothing held: a new stream is opened at the point.
        assert_eq!(choose(&[], 30.0), (None, 30.0));
        // What has arrived plays from memory.
        assert_eq!(choose(&[span(0.0, 40.0, false, true)], 30.0), (Some(0), 30.0));
        // Past what has arrived, a new stream is opened when the archive can send from there,
        assert_eq!(choose(&[span(0.0, 40.0, false, true)], 90.0), (None, 90.0));
        // and the one that is arriving is waited for when it cannot.
        assert_eq!(choose(&[span(0.0, 40.0, false, false)], 90.0), (Some(0), 90.0));
        // Of two that hold the point, the one that begins nearest to it plays.
        assert_eq!(choose(&[span(0.0, 100.0, true, true), span(60.0, 40.0, true, true)], 90.0), (Some(1), 90.0));
        // A stream that begins after the point does not hold it.
        assert_eq!(choose(&[span(60.0, 40.0, true, true)], 30.0), (None, 30.0));
        // A point past the end of a sound that is held whole plays from the start.
        assert_eq!(choose(&[span(0.0, 100.0, true, false)], 150.0), (Some(0), 0.0));
    }

    #[test]
    fn a_found_sound_plays_while_it_arrives_and_again_from_memory() {
        let (p, a) = (player(), Fake::wav(4, 2, false));
        assert_eq!(p.play(&a, 1, "u", Some(4.0), None).unwrap(), json!({"playing": true}));
        let stream = p.st.lock().unwrap().streams[0].stream.clone();
        assert!(!stream.done());
        assert_eq!(at(&p), 0.0);
        until("the first second", || stream.filled() >= RATE as usize);
        assert_eq!(p.status().unwrap()["waiting"], false);
        // A point that has arrived plays from memory.
        p.play(&a, 2, "u", Some(4.0), Some(0.25)).unwrap();
        assert_eq!(at(&p), 0.25);
        // A point that has not is waited for: this archive cannot send the file from there.
        p.play(&a, 3, "u", Some(4.0), Some(0.9)).unwrap();
        assert_eq!(p.status().unwrap(), json!({"url": "u", "at": 0.9, "waiting": true, "error": null}));
        assert_eq!(*a.opened.lock().unwrap(), vec![0.0]);
        a.release();
        until("the whole sound", || stream.done());
        assert_eq!(stream.filled(), RATE as usize * 4);
        assert_eq!(p.status().unwrap()["waiting"], false);
        assert!(a.fetches.lock().unwrap().is_empty());
    }

    #[test]
    fn a_point_further_on_is_opened_there_when_the_archive_can_send_from_there() {
        let (p, a) = (player(), Fake::wav(4, 1, true));
        p.play(&a, 1, "u", Some(4.0), None).unwrap();
        p.play(&a, 2, "u", Some(4.0), Some(0.75)).unwrap();
        assert_eq!(*a.opened.lock().unwrap(), vec![0.0, 0.75]);
        assert_eq!(at(&p), 0.75);
        // The start is still held by the first stream.
        p.play(&a, 3, "u", Some(4.0), Some(0.0)).unwrap();
        assert_eq!(a.opened.lock().unwrap().len(), 2);
        assert_eq!(at(&p), 0.0);
        // Without the sound's length there is no point to open it at.
        p.play(&a, 4, "other", None, Some(0.75)).unwrap();
        assert_eq!(a.opened.lock().unwrap()[2], 0.0);
    }

    #[test]
    fn the_length_of_a_sound_that_came_without_one_is_known_once_it_is_whole() {
        let (p, a) = (player(), Fake::wav(4, 4, false));
        p.play(&a, 1, "u", None, None).unwrap();
        let stream = p.st.lock().unwrap().streams[0].stream.clone();
        until("the whole sound", || stream.done());
        p.play(&a, 2, "u", None, Some(0.5)).unwrap();
        assert_eq!(at(&p), 0.5);
        assert_eq!(a.opened.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_file_that_cannot_be_read_while_it_arrives_is_fetched_first() {
        let (p, a) = (player(), Fake::new(vec![7; 4096], u64::MAX, false));
        // Its first part, with a notice the first time.
        assert_eq!(p.play(&a, 1, "u", Some(10.0), None).unwrap(), json!({"playing": true, "notice": PARTIAL}));
        assert_eq!(p.status().unwrap(), json!({"url": "u", "at": 0.0, "waiting": false, "error": null}));
        // It is not opened or fetched again to play again.
        assert_eq!(p.play(&a, 2, "u", Some(10.0), Some(0.1)).unwrap(), json!({"playing": true, "notice": null}));
        assert!((at(&p) - 0.1).abs() < 1e-9);
        assert_eq!((a.opened.lock().unwrap().len(), a.fetches.lock().unwrap().clone()), (1, vec![false]));
        // A point past its first part fetches the rest, once.
        p.play(&a, 3, "u", Some(10.0), Some(0.9)).unwrap();
        p.play(&a, 4, "u", Some(10.0), Some(0.5)).unwrap();
        assert!((at(&p) - 0.5).abs() < 1e-9);
        assert_eq!((a.opened.lock().unwrap().len(), a.fetches.lock().unwrap().clone()), (1, vec![false, true]));
    }

    #[test]
    fn only_the_last_arriving_sounds_are_kept_and_the_others_stop() {
        let (p, a) = (player(), Fake::wav(4, 1, false));
        for (id, url) in ["a", "b", "c"].into_iter().enumerate() {
            p.play(&a, id as u64, url, Some(4.0), None).unwrap();
        }
        let first = {
            let st = p.st.lock().unwrap();
            assert_eq!(st.streams.iter().map(|h| h.url.as_str()).collect::<Vec<_>>(), vec!["b", "c"]);
            st.streams[0].stream.clone()
        };
        assert!(!first.cancelled());
        // Leaving Discover lets go of the rest.
        p.close();
        assert!(first.cancelled() && p.st.lock().unwrap().streams.is_empty() && p.status().is_none());
        a.release();
        until("the stream to end", || first.done());
        assert!(first.filled() < RATE as usize * 4);
    }

    #[test]
    fn a_stop_ends_its_own_play_and_leaves_a_later_one() {
        let (p, a) = (player(), Fake::wav(4, 4, false));
        p.play(&a, 1, "u", Some(4.0), None).unwrap();
        p.play(&a, 2, "u", Some(4.0), None).unwrap();
        p.stop(Some(1));
        assert!(p.status().is_some());
        p.stop(Some(2));
        assert!(p.status().is_none());
        // A stop that overtakes its play still stops it.
        p.stop(Some(3));
        assert_eq!(p.play(&a, 3, "u", Some(4.0), None).unwrap(), json!({"playing": false}));
        assert!(p.status().is_none());
    }

    #[test]
    fn the_page_is_told_once_when_the_archive_stops_sending() {
        struct Broken(std::io::Cursor<Vec<u8>>);
        impl Read for Broken {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                match self.0.read(buf)? {
                    0 => Err(std::io::ErrorKind::ConnectionReset.into()),
                    n => Ok(n),
                }
            }
        }
        struct Dropping(Vec<u8>);
        impl Archive for Dropping {
            fn incoming(&self, _: &str, _: f64) -> Res<Incoming> {
                Ok(Incoming { body: Box::new(Broken(std::io::Cursor::new(self.0.clone()))), ext: "wav".into(), start: 0.0, jumps: false })
            }
            fn fetched(&self, _: &str, _: Option<f64>, _: bool) -> Res<(Arc<Sound>, bool)> {
                Err("not fetched".into())
            }
        }
        let mut bytes = wav_bytes(&vec![0.5; RATE as usize * 4], RATE, 32);
        bytes.truncate(bytes.len() / 2);
        let p = player();
        p.play(&Dropping(bytes), 1, "u", Some(4.0), None).unwrap();
        let stream = p.st.lock().unwrap().streams[0].stream.clone();
        until("the stream to end", || stream.done());
        assert_eq!(p.status().unwrap()["error"], DROPPED);
        assert_eq!(p.status().unwrap()["error"], Value::Null);
    }
}
