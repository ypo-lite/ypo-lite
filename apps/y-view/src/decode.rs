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

pub(crate) use wic::factory;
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

/// A picture at its full size, its transparency kept: rows from the top,
/// with nothing between them.
pub struct Whole {
    pub pixels: Vec<u8>,
    /// Premultiplied BGRA, or BGR for a picture with no transparency read at
    /// 24 bits.
    pub depth: Depth,
    pub size: (u32, u32),
}

/// Reads all of `file`, turned by `turn` on top of its own orientation, at
/// `depth` if it has no transparency. Takes as long as the picture is large:
/// not for the window's thread.
///
/// # Errors
///
/// Why the file gives no picture: among others, that it is too large.
pub fn whole(file: &std::path::Path, turn: Orientation, depth: Depth) -> Result<Whole, String> {
    let factory = wic::factory().map_err(|error| error.message())?;
    let setting = Setting {
        room: (u32::MAX, u32::MAX),
        backdrop: Backdrop::Keep,
        depth,
        turn,
        part: None,
    };
    let decoded = wic::decode(&factory, file, setting)
        .map_err(|error| failure::message(file, &error.message()))?;
    Ok(Whole {
        pixels: decoded.pixels,
        depth: decoded.depth,
        size: decoded.size,
    })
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
