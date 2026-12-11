//! Compiles `rsc/y-dit.rc` (manifest + version info) into the executable.

fn main() {
    y_build::embed_resources("rsc/y-dit.rc");
}
