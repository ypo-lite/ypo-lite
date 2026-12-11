//! Compiles `rsc/y-dit.rc` (manifest + version info) into the executable.

fn main() {
    y_core::build::embed_resources("rsc/y-dit.rc");
}
