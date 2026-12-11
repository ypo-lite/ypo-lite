//! Compiles `rsc/y-coustic-config.rc` into the executable (version info).

fn main() {
    y_build::embed_resources("rsc/y-coustic-config.rc");
}
