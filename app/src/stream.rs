//! A sound that plays while it arrives: one thread adds samples to its end as they are decoded,
//! and the engine's output callback reads what is there without waiting for anything.
//!
//! The samples sit in pieces of PIECE frames, each written once and never changed after. The
//! callback reads a piece only once `filled` says it is whole, so the two sides share no lock.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

/// Frames per piece. A voice can play what has arrived up to the last whole piece.
pub const PIECE: usize = 16_384;

pub struct Stream {
    /// The device rate the samples are at.
    pub rate: u32,
    /// One or two; a piece holds its frames interleaved.
    channels: usize,
    pieces: Vec<OnceLock<Box<[f32]>>>,
    /// Frames ready to play, from the start.
    filled: AtomicUsize,
    /// Nothing more will be added.
    done: AtomicBool,
    /// Asks the thread that fills it to stop.
    cancelled: Arc<AtomicBool>,
    /// The frame the voice playing it has reached.
    at: AtomicUsize,
}

impl Stream {
    /// Room for `most` frames, taken as they arrive.
    pub fn new(rate: u32, channels: usize, most: usize, cancelled: Arc<AtomicBool>) -> Arc<Self> {
        let pieces = (0..most.div_ceil(PIECE)).map(|_| OnceLock::new()).collect();
        Arc::new(Self { rate, channels: channels.clamp(1, 2), pieces, filled: AtomicUsize::new(0), done: AtomicBool::new(false), cancelled, at: AtomicUsize::new(0) })
    }

    pub fn filled(&self) -> usize {
        self.filled.load(Ordering::Acquire)
    }

    pub fn done(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub fn at(&self) -> usize {
        self.at.load(Ordering::Relaxed)
    }

    pub fn set_at(&self, frame: usize) {
        self.at.store(frame, Ordering::Relaxed);
    }

    /// The left and right samples of a frame below `filled`.
    pub fn frame(&self, frame: usize) -> (f32, f32) {
        match self.pieces.get(frame / PIECE).and_then(OnceLock::get) {
            Some(p) => {
                let i = (frame % PIECE) * self.channels;
                (p[i], p[i + self.channels - 1])
            }
            None => (0.0, 0.0),
        }
    }
}

/// The filling end of a stream.
pub struct Writer {
    stream: Arc<Stream>,
    /// Frames that do not make a whole piece yet.
    part: Vec<f32>,
}

impl Writer {
    pub fn new(stream: Arc<Stream>) -> Self {
        Self { part: Vec::with_capacity(PIECE * stream.channels), stream }
    }

    /// Adds interleaved frames. False once the stream is full.
    pub fn push(&mut self, interleaved: &[f32]) -> bool {
        let size = PIECE * self.stream.channels;
        let mut rest = interleaved;
        while !rest.is_empty() {
            let take = rest.len().min(size - self.part.len());
            self.part.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if self.part.len() == size && !self.put(PIECE) {
                return false;
            }
        }
        true
    }

    /// Hands the callback the piece gathered so far, `frames` of it sound.
    fn put(&mut self, frames: usize) -> bool {
        let s = &self.stream;
        let Some(slot) = s.pieces.get(s.filled() / PIECE) else { return false };
        let mut piece = std::mem::replace(&mut self.part, Vec::with_capacity(PIECE * s.channels));
        piece.resize(PIECE * s.channels, 0.0);
        let _ = slot.set(piece.into_boxed_slice());
        s.filled.fetch_add(frames, Ordering::Release);
        true
    }

    /// Adds what is left and marks the stream as whole.
    pub fn finish(mut self) {
        let frames = self.part.len() / self.stream.channels;
        if frames > 0 {
            self.put(frames);
        }
        self.stream.done.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_show_up_a_whole_piece_at_a_time_and_the_rest_at_the_end() {
        let s = Stream::new(48_000, 2, PIECE * 2, Arc::default());
        let mut w = Writer::new(s.clone());
        let frames: Vec<f32> = (0..PIECE + 10).flat_map(|i| [i as f32, -(i as f32)]).collect();
        assert!(w.push(&frames[..100]));
        assert_eq!(s.filled(), 0);
        assert!(w.push(&frames[100..]));
        assert_eq!((s.filled(), s.done()), (PIECE, false));
        assert_eq!(s.frame(7), (7.0, -7.0));
        w.finish();
        assert_eq!((s.filled(), s.done()), (PIECE + 10, true));
        assert_eq!(s.frame(PIECE + 9), ((PIECE + 9) as f32, -((PIECE + 9) as f32)));
    }

    #[test]
    fn a_full_stream_takes_no_more() {
        let s = Stream::new(48_000, 1, PIECE, Arc::default());
        let mut w = Writer::new(s.clone());
        assert!(w.push(&vec![0.5; PIECE]));
        assert!(!w.push(&vec![0.5; PIECE]));
        assert_eq!(s.filled(), PIECE);
        assert_eq!(s.frame(3), (0.5, 0.5));
    }
}
