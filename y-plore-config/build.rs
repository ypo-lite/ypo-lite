//! Compiles `rsc/y-plore-config.rc` into the executable (version info).

fn main() {
    y_core::build::embed_resources("rsc/y-plore-config.rc");
}
