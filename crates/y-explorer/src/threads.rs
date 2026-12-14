//! Worker threads that answer a window: started by [`spawn`], which says in
//! the log when one cannot start, so that a screen waiting for its answer is
//! not left waiting with nothing said.

/// Starts `job` on a thread named `name`. A thread that cannot start (out of
/// memory or handles) is written to the log (`--stats`) and `false` is
/// returned; the caller goes on as if its worker had found nothing.
pub fn spawn(name: &str, job: impl FnOnce() + Send + 'static) -> bool {
    match std::thread::Builder::new().name(name.into()).spawn(job) {
        Ok(_) => true,
        Err(error) => {
            y_core::log::line(format_args!("the {name} thread could not start: {error}"));
            false
        }
    }
}
