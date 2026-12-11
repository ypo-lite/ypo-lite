//! Colour text rendered by another process.
//!
//! Direct2D and DirectWrite leave megabytes behind in the process that used
//! them, whatever is done afterwards. So an application can have a second copy
//! of itself do the drawing, in three steps:
//!
//! 1. the application calls [`request`], which starts its own executable with
//!    an argument of its choosing;
//! 2. that copy sees the argument, calls [`prerender`] for everything it knows
//!    the application will draw, and ends in [`serve`], which writes what was
//!    rendered to its standard output and exits, taking every byte of Direct2D
//!    with it;
//! 3. `request` reads the answer into the cache
//!    [`Canvas::draw_text_color`](super::Canvas::draw_text_color) draws from,
//!    so the application never loads a DirectX library.
//!
//! Nothing is sent *to* the copy: it works out what to draw by itself, from
//! the same configuration the application has just read. What comes back is
//! only ever parsed as glyph records, strictly bounded ([`super::wire`]).

use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use windows::core::Result;

use super::{ColorFont, GLYPHS, Glyph, wire};
use crate::overlay::{Color, TextAlign};

/// The copy has this long, then it is killed. A first render of a few dozen
/// emoji takes well under a second.
const PATIENCE: Duration = Duration::from_secs(20);

/// Most bytes accepted from the copy: far more than any configuration draws,
/// so a runaway one cannot fill the memory it was started to spare.
const MOST_BYTES: u64 = 64 * 1024 * 1024;

/// `CREATE_NO_WINDOW`: no console flashes up for a copy of a GUI program.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Renders `text` into the cache, if it is not there yet, without drawing it:
/// a helper's way of getting a glyph ready. The arguments are those of
/// [`Canvas::draw_text_color`](super::Canvas::draw_text_color), `size` being
/// its rectangle's.
pub fn prerender(
    text: &str,
    size: (i32, i32),
    font: &ColorFont,
    color: Color,
    align: TextAlign,
) -> Result<()> {
    if size.0 <= 0 || size.1 <= 0 {
        return Ok(());
    }
    GLYPHS.with_borrow_mut(|glyphs| {
        if !glyphs
            .iter()
            .any(|glyph| glyph.is(text, font, color, size, align))
        {
            glyphs.push(Glyph::render(text, font, color, size, align)?);
        }
        Ok(())
    })
}

/// Runs this executable with `argument` and takes in the glyphs it renders,
/// returning how many.
///
/// `Err` for anything that went wrong — not started, no answer in time, a
/// failed exit, an answer that does not parse — and then nothing was added:
/// the caller draws its glyphs itself, as if there were no helper.
pub fn request(argument: &str) -> std::result::Result<usize, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut child = Command::new(exe)
        .arg(argument)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|error| error.to_string())?;

    let answer = read_answer(&mut child);
    if answer.is_err() {
        let _ = child.kill();
    }
    // Reaped in every case, or the process lingers as a zombie handle.
    let status = child.wait().map_err(|error| error.to_string())?;

    let bytes = answer?;
    if !status.success() {
        return Err(format!("the helper failed ({status})"));
    }
    wire::decode(&bytes).ok_or_else(|| "the helper's answer is not valid".to_owned())
}

/// All of `child`'s standard output, read on another thread so that a child
/// that never ends cannot hold this one: after [`PATIENCE`] the caller kills
/// it, which ends the read too.
fn read_answer(child: &mut Child) -> std::result::Result<Vec<u8>, String> {
    let mut stdout = child.stdout.take().ok_or("no standard output")?;
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        // One byte more than allowed, to tell "exactly the limit" from "over".
        let read = (&mut stdout).take(MOST_BYTES + 1).read_to_end(&mut bytes);
        let _ = send.send(read.map(|_| bytes));
    });

    match receive.recv_timeout(PATIENCE) {
        Ok(Ok(bytes)) if bytes.len() as u64 <= MOST_BYTES => Ok(bytes),
        Ok(Ok(_)) => Err("the helper's answer is too big".to_owned()),
        Ok(Err(error)) => Err(error.to_string()),
        Err(_) => Err("the helper did not answer in time".to_owned()),
    }
}

/// The helper's side: runs `prepare` (which calls [`prerender`]), writes
/// every glyph in the cache to standard output and exits. Never returns.
pub fn serve(prepare: impl FnOnce() -> Result<()>) -> ! {
    let sent = prepare().is_ok() && {
        let mut out = std::io::stdout().lock();
        out.write_all(&wire::encode())
            .and_then(|()| out.flush())
            .is_ok()
    };
    // Before exiting, so the libraries are unmapped here rather than torn
    // down by process exit, which takes seconds once anything was drawn.
    super::release();
    std::process::exit(i32::from(!sent))
}
