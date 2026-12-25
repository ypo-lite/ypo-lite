//! Compiles `rsc/y-view-config.rc` into the executable (version info).

fn main() {
    y_build::embed_resources("rsc/y-view-config.rc");
}
