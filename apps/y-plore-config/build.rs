//! Compiles `rsc/y-plore-config.rc` into the executable (version info).

fn main() {
    y_build::embed_resources("rsc/y-plore-config.rc");
}
