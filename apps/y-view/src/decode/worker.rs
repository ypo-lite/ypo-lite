//! The decoding thread. It is given the whole list of what is wanted, the one
//! to be seen first; a newer list replaces it between two pictures, so
//! walking quickly through files decodes only where one stops.

use std::sync::mpsc::{Receiver, Sender, channel};

use windows::Win32::Graphics::Imaging::IWICImagingFactory;

use super::{Picture, Reply, Request, failure, wic};

/// The way to the thread; it ends when this is dropped.
pub struct Worker {
    requests: Sender<Vec<Request>>,
}

impl Worker {
    /// Starts the thread; `answer` is called on it with each reply.
    ///
    /// # Errors
    ///
    /// Windows refuses the thread.
    pub fn start(answer: impl Fn(Reply) + Send + 'static) -> std::io::Result<Worker> {
        let (requests, received) = channel();
        std::thread::Builder::new()
            .name("decoder".into())
            .spawn(move || run(&received, &answer))?;
        Ok(Worker { requests })
    }

    /// Replaces what is wanted.
    pub fn ask(&self, wanted: Vec<Request>) {
        // Fails only if the thread is gone, which a panic alone does.
        let _ = self.requests.send(wanted);
    }
}

fn newest(requests: &Receiver<Vec<Request>>) -> Option<Vec<Request>> {
    std::iter::from_fn(|| requests.try_recv().ok()).last()
}

fn run(requests: &Receiver<Vec<Request>>, answer: &impl Fn(Reply)) {
    let mut factory = None;
    while let Ok(mut wanted) = requests.recv() {
        wanted = newest(requests).unwrap_or(wanted);
        let mut at = 0;
        while let Some(request) = wanted.get(at).cloned() {
            at += 1;
            let result = picture(&mut factory, &request);
            // Looked for before answering: a list that is already here was
            // made without this answer, so it may ask for it again.
            if let Some(mut newer) = newest(requests) {
                newer.retain(|next| next.file != request.file || next.setting != request.setting);
                wanted = newer;
                at = 0;
            }
            answer(Reply { request, result });
        }
    }
}

fn picture(factory: &mut Option<IWICImagingFactory>, request: &Request) -> Result<Picture, String> {
    let file = &request.file;
    let bytes = match std::fs::metadata(file) {
        Ok(found) if found.is_file() => found.len(),
        Ok(_) => return Err(format!("Not a file: {}", file.display())),
        Err(_) => return Err(format!("Not found: {}", file.display())),
    };
    if factory.is_none() {
        *factory = wic::factory().ok();
    }
    let Some(factory) = factory else {
        return Err("Windows' picture codecs cannot be started".into());
    };
    let setting = request.setting;
    let decoded = wic::decode(factory, file, setting)
        .map_err(|error| failure::message(file, &error.message()))?;
    Ok(Picture {
        pixels: decoded.pixels,
        depth: setting.depth,
        size: decoded.size,
        natural: decoded.natural,
        rect: decoded.rect,
        turn: setting.turn,
        file: file.clone(),
        bytes,
    })
}
