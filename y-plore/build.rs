//! Compiles `rsc/y-plore.rc` (manifest + version info) into every executable.

fn main() {
    y_core::build::embed_resources("rsc/y-plore.rc");
}
