//! Compiles `rsc/y-view.rc` (manifest + version info) into the executable.

fn main() {
    y_build::embed_resources("rsc/y-view.rc");
}
