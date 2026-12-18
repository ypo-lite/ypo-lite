//! A picture from a file, at the size it is shown. `wic` asks Windows'
//! codecs, `pack` drops what is not shown, `failure` words what went wrong,
//! `worker` does it on a thread of its own, where the codecs are loaded by
//! the first request and not before.

mod failure;
mod pack;
mod wic;
mod worker;

use std::path::PathBuf;

use crate::backdrop::Backdrop;
use crate::orientation::Orientation;
use crate::view::{Part, Rect};

pub use worker::Worker;

/// How the pixels of a decoded picture are held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Depth {
    /// BGR: nothing is kept that is not seen.
    #[default]
    Bits24,
    /// BGRA, as decoded: a third more memory, one conversion less.
    Bits32,
}

impl Depth {
    pub fn bits(self) -> u16 {
        match self {
            Depth::Bits24 => 24,
            Depth::Bits32 => 32,
        }
    }
}

/// What a picture is decoded for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    /// The pixels there are to show it in.
    pub room: (u32, u32),
    pub backdrop: Backdrop,
    pub depth: Depth,
    /// The turn asked by the user, on top of the file's own.
    pub turn: Orientation,
    /// Of a picture that does not fit: what of it, and at what size.
    pub part: Option<Part>,
}

/// A picture to decode.
#[derive(Clone)]
pub struct Request {
    pub file: PathBuf,
    pub setting: Setting,
    /// The one to be seen now, not a neighbour read ahead.
    pub urgent: bool,
}

/// A decoded picture, upright and opaque.
pub struct Picture {
    /// Rows from the top, as `depth` says; each a multiple of 4 bytes.
    pub pixels: Vec<u8>,
    pub depth: Depth,
    /// Of `pixels`.
    pub size: (u32, u32),
    /// Of the picture in the file, upright and turned.
    pub natural: (u32, u32),
    /// What of it the pixels show, in its own pixels.
    pub rect: Rect,
    /// The turn it was asked with.
    pub turn: Orientation,
    pub file: PathBuf,
    pub bytes: u64,
}

/// What a request gave: the picture, or why there is none.
pub struct Reply {
    pub request: Request,
    pub result: Result<Picture, String>,
}
